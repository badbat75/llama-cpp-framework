//! Starting, stopping and probing the `default` llama-server instance, behind
//! one seam with two backends: `Direct` (the configurator spawns and kills the
//! process itself, `runstate`) and `Manager` (the manager service runs it, asked
//! through `pai_core::client`). `backend()` picks the one of this OS.

use crate::server_cfg::ServerConfig;
use crate::strings;
use pai_core::client::{
    Affected, ClientError, DownloadJob, InstanceInfo, InstanceProfileInfo, InstanceState,
    ManagerClient, ProfileName,
};
use pai_core::engine::{instance_engine, Engine};
use pai_core::model_pool;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The instance every caller of this seam acts on.
pub const INSTANCE: &str = "default";

/// The instance the command in progress acts on (V3b): `pai` sets it from
/// `--instance` and `resolve_instance`, and clears it when the command ends.
/// `None` leaves every backend on the instance it was made for.
static CHOSEN: Mutex<Option<String>> = Mutex::new(None);

/// Set the instance the command acts on, or clear it with `None`.
pub fn choose_instance(id: Option<String>) {
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = id;
}

/// The instance a command acts on, from the record the manager answers. A
/// `given` name is an id the record lists, else the one whose display name
/// matches it (trimmed, ignoring case); with nothing given, the only instance,
/// else `default`.
pub fn resolve_instance(given: Option<&str>, instances: &[InstanceInfo]) -> Result<String, String> {
    fn candidates(list: &[&InstanceInfo]) -> String {
        list.iter()
            .map(|i| format!("{} ({})", i.display, i.id))
            .collect::<Vec<_>>()
            .join(", ")
    }
    if instances.is_empty() {
        return Err(strings::t("instance-empty"));
    }
    let all: Vec<&InstanceInfo> = instances.iter().collect();
    match given {
        Some(name) => {
            if let Some(i) = instances.iter().find(|i| i.id == name) {
                return Ok(i.id.clone());
            }
            let wanted = name.trim().to_lowercase();
            let named: Vec<&InstanceInfo> = instances
                .iter()
                .filter(|i| i.display.trim().to_lowercase() == wanted)
                .collect();
            match named.as_slice() {
                [one] => Ok(one.id.clone()),
                [] => Err(strings::fill(
                    "instance-no-match",
                    &[&name, &candidates(&all)],
                )),
                _ => Err(strings::fill(
                    "instance-ambiguous",
                    &[&name, &candidates(&named)],
                )),
            }
        }
        None => match instances {
            [only] => Ok(only.id.clone()),
            _ if instances.iter().any(|i| i.id == INSTANCE) => Ok(INSTANCE.to_string()),
            _ => Err(strings::fill("instance-ask", &[&candidates(&all)])),
        },
    }
}

/// The profile of `kind` that `given` names (V4a), from the rows of
/// `profile_names`: an exact id of that kind, else the one whose name matches
/// it ignoring case and outer spaces.
pub fn resolve_profile(kind: &str, given: &str, names: &[ProfileName]) -> Result<String, String> {
    let of_kind: Vec<&ProfileName> = names.iter().filter(|p| p.kind == kind).collect();
    if let Some(p) = of_kind.iter().find(|p| p.id == given) {
        return Ok(p.id.clone());
    }
    let wanted = given.trim().to_lowercase();
    let named: Vec<&ProfileName> = of_kind
        .iter()
        .copied()
        .filter(|p| p.name.trim().to_lowercase() == wanted)
        .collect();
    match named.as_slice() {
        [one] => Ok(one.id.clone()),
        [] => {
            let all: Vec<&str> = of_kind.iter().map(|p| p.name.as_str()).collect();
            Err(strings::fill(
                "profile-no-match",
                &[&given, &kind, &all.join(", ")],
            ))
        }
        _ => {
            let each: Vec<String> = named
                .iter()
                .map(|p| format!("{} ({})", p.name, p.id))
                .collect();
            Err(strings::fill(
                "profile-ambiguous",
                &[&given, &kind, &each.join(", ")],
            ))
        }
    }
}

/// A connected manager client, shared by the GUI's worker threads.
pub type Client = Box<dyn ManagerClient + Send + Sync>;

/// How the `Manager` backend connects, called on its first use.
pub type Connect = Box<dyn Fn() -> Result<Client, ClientError> + Send + Sync>;

/// Who runs llama-server.
pub enum Backend {
    /// The configurator itself: `runstate`. Built on macOS only (`backend_kind`).
    Direct,
    /// The manager service.
    Manager(ManagerBackend),
}

/// The `Manager` backend: a client connected lazily.
pub struct ManagerBackend {
    connect: Connect,
    /// The client once a connect has succeeded; shared out by `Arc` so a long
    /// call (a stop waiting for the exit) does not hold the lock other
    /// threads' probes need.
    client: Mutex<Option<Arc<Client>>>,
    /// Whether the manager has withheld the API key from a read of the
    /// server file in this process: sticky, so a later full read (polkit's
    /// cached authorization) never clears it.
    withheld: AtomicBool,
    /// The instance the calls name: `INSTANCE` until `Backend::for_instance`.
    instance: String,
}

impl ManagerBackend {
    /// A backend that connects with `connect` on its first use, not now.
    pub fn new(connect: Connect) -> ManagerBackend {
        ManagerBackend {
            connect,
            client: Mutex::new(None),
            withheld: AtomicBool::new(false),
            instance: INSTANCE.to_string(),
        }
    }

    /// The connected client, connecting now if no connect has succeeded yet.
    fn client(&self) -> Result<Arc<Client>, ClientError> {
        let mut slot = self.client.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = slot.as_ref() {
            return Ok(c.clone());
        }
        let c = Arc::new((self.connect)()?);
        *slot = Some(c.clone());
        Ok(c)
    }

    /// The node's models folder the manager names (`ModelsDir()`, F3a): `""`
    /// when none is set, `Err` when the call fails.
    pub fn models_dir(&self) -> Result<String, ClientError> {
        self.client()?.models_dir()
    }

    /// The instance the calls name: the one the command chose
    /// (`choose_instance`), else the one `Backend::for_instance` made this for.
    fn instance_id(&self) -> String {
        CHOSEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_else(|| self.instance.clone())
    }

    fn is_running(&self) -> bool {
        self.client()
            .and_then(|c| c.status(&self.instance_id()))
            .is_ok_and(|s| {
                matches!(
                    s,
                    InstanceState::Active | InstanceState::Activating | InstanceState::Deactivating
                )
            })
    }

    fn start(&self) -> Result<Option<ServerConfig>, ClientError> {
        if self.is_running() {
            return Ok(None);
        }
        self.client()?.start(&self.instance_id())?;
        Ok(Some(self.server_config()))
    }

    fn stop(&self) -> Result<bool, ClientError> {
        self.client()?.stop(&self.instance_id())?;
        // The manager queues the stop: wait for the unit to be gone, as
        // `runstate::stop` waits for the process.
        Ok(crate::runstate::wait_gone(
            || self.is_running(),
            crate::runstate::STOP_GRACE,
            STOP_POLL,
        ))
    }

    fn restart(&self) -> Result<Option<ServerConfig>, ClientError> {
        self.client()?.restart(&self.instance_id())?;
        Ok(Some(self.server_config()))
    }

    /// The instance's config as the manager holds it; defaults when it has
    /// none or cannot be read, as `server_cfg::load` reads a missing file.
    fn server_config(&self) -> ServerConfig {
        let text = self.read_config(ConfigFile::Server).ok().flatten();
        crate::server_cfg::from_text(&text.unwrap_or_default())
    }

    /// The manager's name of `file`: the model profiles pair keeps its name,
    /// the server file is the profile the record names for the instance the
    /// calls name, `server@<server_profile>.ini`. `Instances()` is the only
    /// source of the name: a record that cannot be read, and an instance the
    /// record does not list, answer the manager's own error, never a fall back
    /// to the file named after the id, which the instance does not read.
    fn manager_name(&self, file: ConfigFile) -> Result<String, ClientError> {
        if file != ConfigFile::Server {
            return Ok(file.manager_name());
        }
        let id = self.instance_id();
        let row = self
            .client()?
            .instances()?
            .into_iter()
            .find(|i| i.id == id)
            .ok_or(ClientError::NoInstance)?;
        // S6d1 (`ARCHITECTURE.md`, "S6d decisions" 4): a Strata row's server profile is not this
        // command's to read or write, so the refusal comes before any file is named.
        if row.engine == pai_core::engine::Engine::Strata.name() {
            return Err(ClientError::InstanceEngineStrata);
        }
        let profile = row.server_profile.ok_or(ClientError::NoInstance)?;
        Ok(format!("server@{profile}.ini"))
    }

    /// The name to show the user, in a path: the profile's when the record
    /// answers, the id's when it cannot be read. A name to show, never one to
    /// read or write.
    fn display_name(&self, file: ConfigFile) -> String {
        self.manager_name(file).unwrap_or_else(|_| match file {
            ConfigFile::Server => format!("server@{}.ini", self.instance_id()),
            _ => file.manager_name(),
        })
    }

    /// The manager's record of the model profiles' neutral keys; `None` on a
    /// node that has none. A refused read is an error, never "no record".
    fn record(&self) -> Result<Option<String>, ClientError> {
        Ok(self.client()?.read_file(RECORD_FILE)?.map(|f| f.text))
    }

    /// The file as the manager answers it, its error kept whole (a `NoInstance`
    /// stays one, for a caller that reads a missing instance as no profile).
    /// With a record, `models.ini` is read as the view of the two, in
    /// llama.cpp's names (`ARCHITECTURE.md`, "Engine-neutral model profiles").
    pub fn read_config(&self, file: ConfigFile) -> Result<Option<String>, ClientError> {
        let read = self.client()?.read_file(&self.manager_name(file)?)?;
        if file == ConfigFile::Server && read.as_ref().is_some_and(|f| f.withheld) {
            self.withheld.store(true, Ordering::Relaxed);
        }
        let text = read.map(|f| f.text);
        if file == ConfigFile::Models {
            if let Some(form) = &text {
                if let Some(record) = self.record()? {
                    return Ok(Some(model_pool::view(Engine::LlamaCpp, &record, form)));
                }
            }
        }
        Ok(text)
    }

    /// A server file written with no key after a withheld read asks the
    /// manager to keep the key it holds. With a record, a write of `models.ini`
    /// is split again: the record first, only when a value moved, then the form.
    fn write_config(&self, file: ConfigFile, contents: &str) -> Result<(), ClientError> {
        if file == ConfigFile::Models {
            if let Some(record) = self.record()? {
                let after = record_after(&record, contents);
                if after != record {
                    self.client()?.write_file(RECORD_FILE, &after, false)?;
                }
                let (_, form) = model_pool::split(Engine::LlamaCpp, contents);
                let name = self.manager_name(file)?;
                return self.client()?.write_file(&name, &form, false);
            }
        }
        let keep = file == ConfigFile::Server
            && self.withheld.load(Ordering::Relaxed)
            && crate::server_cfg::from_text(contents)
                .opencode_api_key
                .is_none();
        self.client()?
            .write_file(&self.manager_name(file)?, contents, keep)
    }
}

/// A per-user file's text, `None` when it does not exist.
pub(crate) fn read_user_file(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Replace the per-user record.
fn write_user_record(text: &str) -> Result<(), String> {
    let path = crate::paths::user_model_profiles_ini();
    crate::ini::atomic_write(&path, text).map_err(|e| e.to_string())
}

/// The manager's name of the record of the model profiles' neutral keys.
const RECORD_FILE: &str = "model-profiles.ini";

/// `record` as a write of the view `text` leaves it: each section `text` holds
/// takes its neutral values from there, a value gone from it leaving the
/// record too. An unmoved value keeps its bytes, and so does every section
/// `text` does not hold (another engine's).
fn record_after(record: &str, text: &str) -> String {
    use pai_core::ini;
    let (written, _) = model_pool::split(Engine::LlamaCpp, text);
    let eol = ini::detect_eol(if record.is_empty() { text } else { record });
    let mut out = record.to_string();
    for section in ini::parse_sections(text) {
        let id = section.id.as_str();
        if id == "*" {
            continue;
        }
        let keys = |t: &str| -> std::collections::BTreeMap<String, String> {
            ini::section_keys(t, id).into_iter().collect()
        };
        let (new, old) = (keys(&written), keys(record));
        for key in model_pool::NEUTRAL_KEYS {
            match new.get(key) {
                Some(value) if old.get(key) != Some(value) => {
                    if ini::text::section_text(&out, id).is_none() {
                        if !out.is_empty() {
                            out = format!("{}{eol}{eol}", out.trim_end_matches(['\r', '\n']));
                        }
                        out.push_str(&format!("[{id}]{eol}"));
                    }
                    out = ini::text::set_key(&out, id, key, value);
                }
                None if old.contains_key(key) => out = ini::text::remove_key(&out, id, key),
                _ => {}
            }
        }
    }
    out
}

/// A rendered section with every neutral value under its neutral name, as a
/// node with the record shows and creates a model profile.
pub fn neutral_spelling(section: &str) -> String {
    section
        .split_inclusive('\n')
        .map(|line| {
            line.split_once('=')
                .and_then(|(key, rest)| {
                    model_pool::neutral_key(Engine::LlamaCpp, key.trim_end())
                        .map(|neutral| format!("{neutral} ={rest}"))
                })
                .unwrap_or_else(|| line.to_string())
        })
        .collect()
}

/// How often a stop asks whether the instance is gone.
const STOP_POLL: Duration = Duration::from_millis(250);

/// A configuration file of the instance: read and written only through this
/// seam, from the manager on Linux and from the per-user files on `Direct`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigFile {
    /// The instance's server profile file, `server@<server_profile>.ini`, the
    /// profile `Instances()` names (`server.ini` per user).
    Server,
    /// `models.ini`.
    Models,
    /// `models.ini.disabled`.
    ModelsDisabled,
}

impl ConfigFile {
    #[cfg(any(test, feature = "test-support"))]
    pub const ALL: [ConfigFile; 3] = [
        ConfigFile::Server,
        ConfigFile::Models,
        ConfigFile::ModelsDisabled,
    ];

    /// The file's name among the manager's files, for the `default` instance.
    /// The seam names the server file of the instance a command acts on itself
    /// ([`ManagerBackend::manager_name`]).
    pub fn manager_name(self) -> String {
        match self {
            ConfigFile::Server => format!("server@{INSTANCE}.ini"),
            ConfigFile::Models => "models.ini".into(),
            ConfigFile::ModelsDisabled => "models.ini.disabled".into(),
        }
    }

    /// The per-user file `Direct` reads and writes.
    fn user_path(self) -> PathBuf {
        match self {
            ConfigFile::Server => crate::paths::server_ini(),
            ConfigFile::Models => crate::paths::models_ini(),
            ConfigFile::ModelsDisabled => crate::paths::models_disabled_ini(),
        }
    }
}

impl Backend {
    /// Start the instance: `Ok(Some(cfg))` with the config it was started
    /// with, `Ok(None)` when it was already running, `Err` with the text to show.
    pub fn start(&self) -> Result<Option<ServerConfig>, String> {
        match self {
            Backend::Direct => crate::runstate::start().map_err(|e| e.to_string()),
            Backend::Manager(m) => m.start().map_err(|e| e.text()),
        }
    }

    /// Stop the instance: `Ok(true)` once it is gone, `Ok(false)` when it is
    /// still running after the grace, `Err` with the text to show.
    pub fn stop(&self) -> Result<bool, String> {
        match self {
            Backend::Direct => Ok(crate::runstate::stop()),
            Backend::Manager(m) => m.stop().map_err(|e| e.text()),
        }
    }

    /// Stop and start again; what `start` returns.
    pub fn restart(&self) -> Result<Option<ServerConfig>, String> {
        match self {
            Backend::Direct => {
                // `stop()` returns only once the old router and its children
                // are gone: starting earlier saw the old process and launched
                // nothing.
                if !crate::runstate::stop() {
                    return Err(strings::fill(
                        "old-server-still-running",
                        &[&crate::runstate::STOP_GRACE.as_secs()],
                    ));
                }
                std::thread::sleep(Duration::from_millis(1000));
                crate::runstate::start().map_err(|e| e.to_string())
            }
            Backend::Manager(m) => m.restart().map_err(|e| e.text()),
        }
    }

    /// Whether a llama-server of the instance is there.
    pub fn is_running(&self) -> bool {
        match self {
            Backend::Direct => crate::runstate::is_running(),
            Backend::Manager(m) => m.is_running(),
        }
    }

    /// The file's text, `Ok(None)` when it does not exist yet, `Err` with the
    /// text to show.
    pub fn read_config(&self, file: ConfigFile) -> Result<Option<String>, String> {
        match self {
            Backend::Direct => {
                let text = read_user_file(&file.user_path()).map_err(|e| e.to_string())?;
                if file != ConfigFile::Server {
                    if let Some(form) = &text {
                        if let Some(record) = self.record().map_err(|e| e.text())? {
                            return Ok(Some(model_pool::view(Engine::LlamaCpp, &record, form)));
                        }
                    }
                }
                Ok(text)
            }
            Backend::Manager(m) => m.read_config(file).map_err(|e| e.text()),
        }
    }

    /// Replace the file with `contents`; `Err` with the text to show (a
    /// refusal of the manager in the user's language).
    pub fn write_config(&self, file: ConfigFile, contents: &str) -> Result<(), String> {
        match self {
            Backend::Direct => {
                let path = file.user_path();
                let mut contents = contents.to_string();
                if file != ConfigFile::Server {
                    if let Some(record) = self.record().map_err(|e| e.text())? {
                        let after = record_after(&record, &contents);
                        if after != record {
                            write_user_record(&after)?;
                        }
                        contents = model_pool::split(Engine::LlamaCpp, &contents).1;
                    }
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                crate::ini::atomic_write(&path, &contents).map_err(|e| e.to_string())
            }
            Backend::Manager(m) => m.write_config(file, contents).map_err(|e| e.text()),
        }
    }

    /// The record of the model profiles' neutral keys, the per-user one on
    /// `Direct`; `None` where there is none.
    pub fn record(&self) -> Result<Option<String>, ClientError> {
        match self {
            Backend::Direct => read_user_file(&crate::paths::user_model_profiles_ini())
                .map_err(|e| ClientError::Io(e.to_string())),
            Backend::Manager(m) => m.record(),
        }
    }

    /// Take the record's section of `old` with its profile: removed when `new`
    /// is `None`, renamed when `new` differs in letter case only. `Direct`
    /// only: the manager's verbs keep their own record.
    pub(crate) fn drop_record_section(&self, old: &str, new: Option<&str>) -> Result<(), String> {
        if !matches!(self, Backend::Direct) {
            return Ok(());
        }
        let Some(record) = self.record().map_err(|e| e.text())? else {
            return Ok(());
        };
        let after = match new {
            Some(new) if new.eq_ignore_ascii_case(old) => {
                crate::ini::text::rename_section(&record, old, new).ok()
            }
            _ => crate::ini::text::delete_section(&record, old),
        };
        match after {
            Some(after) => write_user_record(&after),
            None => Ok(()),
        }
    }

    /// Replace the record, to put back the text `record` answered.
    pub(crate) fn write_record(&self, text: &str) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.write_file(RECORD_FILE, text, false),
        }
    }

    /// Whether the manager has once withheld `OpencodeApiKey` in this
    /// process, from a read of the server file (the caller may not
    /// configure); a server write with no key then asks the manager to keep
    /// its own, even after a later full read.
    pub fn api_key_withheld(&self) -> bool {
        match self {
            Backend::Direct => false,
            Backend::Manager(m) => m.withheld.load(Ordering::Relaxed),
        }
    }

    /// Where the file is, to show the user.
    pub fn config_path(&self, file: ConfigFile) -> PathBuf {
        match self {
            Backend::Direct => file.user_path(),
            Backend::Manager(m) => crate::paths::engine_config_dir().join(m.display_name(file)),
        }
    }
}

impl Backend {
    /// The backend acting on instance `id`. `Direct` runs the one instance
    /// the configurator owns, so it is returned as it is.
    pub fn for_instance(self, id: &str) -> Backend {
        match self {
            Backend::Direct => Backend::Direct,
            Backend::Manager(mut m) => {
                m.instance = id.to_string();
                Backend::Manager(m)
            }
        }
    }

    /// Whether the instance starts when the system starts, as the manager
    /// reads it from the service manager; `Err` with the text to show.
    /// `Direct` has no service manager to ask: no manager is there.
    pub fn boot_enabled(&self) -> Result<bool, String> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable.text()),
            Backend::Manager(m) => m
                .client()
                .and_then(|c| c.boot_enabled(&m.instance_id()))
                .map_err(|e| e.text()),
        }
    }

    /// Make the instance start when the system starts, or not; `Err` with
    /// the text to show (a refusal of the manager in the user's language).
    pub fn set_boot_enabled(&self, enabled: bool) -> Result<(), String> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable.text()),
            Backend::Manager(m) => m
                .client()
                .and_then(|c| c.set_boot_enabled(&m.instance_id(), enabled))
                .map_err(|e| e.text()),
        }
    }
}

impl Backend {
    /// The gateway keys (GW2c): the manager makes, lists and removes them. `Direct`
    /// has no manager, so each verb answers that none is there.
    pub fn create_api_key(&self, name: &str) -> Result<pai_core::api_keys::Key, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.create_api_key(name),
        }
    }

    /// The gateway keys' rows, without their text or hash (GW2c).
    pub fn list_api_keys(&self) -> Result<Vec<pai_core::client::ApiKeyInfo>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.list_api_keys(),
        }
    }

    /// Remove the gateway key of `id` (GW2c).
    pub fn delete_api_key(&self, id: &str) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.delete_api_key(id),
        }
    }

    /// The framework's own settings as the manager reads them (NS4b): the four
    /// settings and the gateway's facts. `Direct` has no manager, so each verb
    /// answers that none is there.
    pub fn node_settings(&self) -> Result<pai_core::client::NodeSettingsReply, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.node_settings(),
        }
    }

    /// Write one of the framework's own settings (NS4b): `expected` is the
    /// value the caller read, and the manager answers `Changed` when the file
    /// moved under it.
    pub fn set_node_setting(
        &self,
        key: &str,
        value: &str,
        expected: &str,
    ) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.set_node_setting(key, value, expected),
        }
    }

    /// NS7b: switch the gateway's unit on and off through the manager's
    /// `SetGatewayEnabled`. `Direct` has no manager, so it answers that none
    /// is there.
    pub fn set_gateway_enabled(&self, on: bool) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.set_gateway_enabled(on),
        }
    }

    /// The model profile verbs a caller asks of the manager (ARCHITECTURE.md
    /// "Instance profiles", IP7c). `Direct` has no manager and no instance
    /// profile pool, only the per-user files `model_profiles::save` writes, so
    /// every one of these answers there that no manager is there.
    ///
    /// Remove the model profile `id` from the pool, answering what the delete
    /// re-rendered (V4b). The manager refuses one an instance profile lists.
    pub fn delete_model_profile(&self, id: &str) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.delete_model_profile(id),
        }
    }

    /// The files the model profile `profile` links as the manager sees them
    /// (CM3b): the user who asks may not see into the models folder.
    pub fn linked_files(
        &self,
        profile: &str,
    ) -> Result<Vec<pai_core::client::LinkedFileRow>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.linked_files(profile),
        }
    }

    /// Remove the model profile `profile` and the files of the asked `roles`
    /// the manager may delete, answering what it removed (PLAN 26). The
    /// manager refuses one an instance profile lists, and a file another
    /// profile still links unless `even_if_shared`.
    pub fn delete_model_profile_with_files(
        &self,
        profile: &str,
        roles: &[pai_core::linked_files::Role],
        even_if_shared: bool,
    ) -> Result<pai_core::client::DeletedFiles, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => {
                m.client()?
                    .delete_model_profile_with_files(profile, roles, even_if_shared)
            }
        }
    }

    /// Create a model profile named `name` from its `values`, or a copy of
    /// `from` when it is not empty; answers the id the manager drew (V4b).
    pub fn create_model_profile_named(
        &self,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.create_model_profile_named(name, from, values),
        }
    }

    /// `StartDownload` (DL1): starts the manager's download job for `file` of
    /// `repo` with its `sidecars` words, creating the model profile `name`;
    /// answers the job's id. Read the job through [`Backend::downloads`].
    pub fn start_download(
        &self,
        repo: &str,
        file: &str,
        sidecars: &[String],
        name: &str,
    ) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.start_download(repo, file, sidecars, name),
        }
    }

    /// The manager's download job rows (DL1, CM6m).
    pub fn downloads(&self) -> Result<Vec<DownloadJob>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.downloads(),
        }
    }

    /// The default name of a Shadow of `model` (STEP 31): the model profile's
    /// served name made of the model id charset. A model the names do not hold
    /// is named by its id.
    fn default_shadow_name(&self, model: &str) -> String {
        let names = self.profile_names().unwrap_or_default();
        pai_core::instance_profiles::default_shadow_name_of(&names, model)
    }

    /// Give the instance profile `profile` a Shadow of the model profile `model`,
    /// with an empty entry, named by the model profile's served name: answers the
    /// Shadow's id the manager drew, beside what the add re-rendered (IP4a). Every
    /// follow-up write of that entry names this id, never `model`.
    pub fn add_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
    ) -> Result<(String, Affected), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.add_instance_profile_shadow(
                profile,
                model,
                &self.default_shadow_name(model),
                "",
                "",
            ),
        }
    }

    /// Give the instance profile `profile` a Shadow of `model` named `name`
    /// (STEP 31), holding the hardware keys of the entry `[<from_profile>/<from_model>]`
    /// when `from_profile` is not empty. Answers the Shadow's id and the affected
    /// answer.
    pub fn add_instance_profile_shadow(
        &self,
        profile: &str,
        model: &str,
        name: &str,
        from_profile: &str,
        from_model: &str,
    ) -> Result<(String, Affected), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.add_instance_profile_shadow(
                profile,
                model,
                name,
                from_profile,
                from_model,
            ),
        }
    }

    /// As [`Self::add_instance_profile_shadow`], named by the served name of
    /// `model` when `name` is not given, the first free of its `_cpNN` names when
    /// the default is taken (STEP 31). Answers the name the Shadow took, its id
    /// and the affected answer.
    pub fn add_instance_profile_shadow_default(
        &self,
        profile: &str,
        model: &str,
        name: Option<&str>,
        from_profile: &str,
        from_model: &str,
    ) -> Result<(String, String, Affected), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => match name {
                Some(name) => m
                    .client()?
                    .add_instance_profile_shadow(profile, model, name, from_profile, from_model)
                    .map(|(id, affected)| (name.to_string(), id, affected)),
                None => {
                    let client = m.client()?;
                    pai_core::client::add_shadow_first_free(
                        &**client,
                        profile,
                        model,
                        &self.default_shadow_name(model),
                        from_profile,
                        from_model,
                    )
                }
            },
        }
    }

    /// Give the instance profile `profile` the model profile `model` holding
    /// exactly the settings of the entry `[<from_profile>/<from_model>]`,
    /// answering what the copy re-rendered (PLAN.md step 17). The Shadow is named
    /// by the model profile's served name.
    pub fn add_instance_profile_model_from(
        &self,
        profile: &str,
        model: &str,
        from_profile: &str,
        from_model: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m
                .client()?
                .add_instance_profile_shadow(
                    profile,
                    model,
                    &self.default_shadow_name(model),
                    from_profile,
                    from_model,
                )
                .map(|(_, affected)| affected),
        }
    }

    /// Copies the instance profile `from` to a new profile `profile`, carrying
    /// only the entries `carry` names (S20b), answering as the copy answers.
    pub fn copy_instance_profile_carrying(
        &self,
        from: &str,
        profile: &str,
        carry: &[&str],
    ) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m
                .client()?
                .copy_instance_profile_carrying(from, profile, carry),
        }
    }

    /// Take the model profile `model` out of the instance profile `profile`,
    /// its entry with it, answering what the removal re-rendered (IP7d).
    pub fn remove_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.remove_instance_profile_model(profile, model),
        }
    }

    /// The pool's instance profiles, in the pool's order (IP7d). The list
    /// answers no revision: the pool has one text, and only
    /// [`Self::instance_profile_detail`] reads it.
    pub fn instance_profile_list(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.instance_profiles(),
        }
    }

    /// One instance profile of the pool: its server profile, the model
    /// profiles its entry sections name, and the pool's text as the revision
    /// [`Self::set_instance_profile_model`] of this moment sends (IP7d).
    pub fn instance_profile_detail(
        &self,
        profile: &str,
    ) -> Result<InstanceProfileInfo, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.instance_profile(profile),
        }
    }

    /// Add the instance profile `profile` to the pool, reading the engine's
    /// server profile `server` (IP7d). The pool's record answers nothing else:
    /// an instance that starts uses the new pair at its next start.
    pub fn create_instance_profile(&self, profile: &str, server: &str) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.create_instance_profile(profile, server),
        }
    }

    /// The display names of every profile of the three kinds (V4a).
    pub fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.profile_names(),
        }
    }

    /// The server profile rows the manager answers, each with its engine (S7m2).
    pub fn server_profiles(&self) -> Result<Vec<pai_core::client::ServerProfileInfo>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.server_profiles(),
        }
    }

    /// Creates the instance profile `name` running `server_profile`, or a copy
    /// of `from` when it is not empty; answers the id the manager drew (V4a).
    pub fn create_instance_profile_named(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => {
                m.client()?
                    .create_instance_profile_named(name, server_profile, from)
            }
        }
    }

    /// Creates the instance profile `name` running `server_profile`, copying
    /// `from` and carrying only the entries `carry` names (S20b); answers the
    /// id the manager drew.
    pub fn create_instance_profile_named_carrying(
        &self,
        name: &str,
        server_profile: &str,
        from: &str,
        carry: &[&str],
    ) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.create_instance_profile_named_carrying(
                name,
                server_profile,
                from,
                carry,
            ),
        }
    }

    /// Remove the instance profile `profile` from the pool: the manager
    /// refuses one an instance runs, no client checks it here (IP7d).
    pub fn delete_instance_profile(&self, profile: &str) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.delete_instance_profile(profile),
        }
    }

    /// Point the instance profile `profile` at the engine's server profile
    /// `server`, answering what the switch re-rendered (IP7d).
    pub fn set_instance_profile_server(
        &self,
        profile: &str,
        server: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.set_instance_profile_server(profile, server),
        }
    }

    /// The instance profile pool's text, as `GetInstanceProfile` answers it:
    /// the revision [`Self::set_instance_profile_model`] of this moment needs.
    pub fn instance_profile_pool(&self, profile: &str) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => Ok(m.client()?.instance_profile(profile)?.revision),
        }
    }

    /// Save the entry `[<profile>/<model>]` whole: the keys of `values` and
    /// none else. `pool` is the text just read from
    /// [`Self::instance_profile_pool`], so a pool that moved under the caller
    /// is the manager's `Changed`, never an overwrite.
    pub fn set_instance_profile_model(
        &self,
        profile: &str,
        model: &str,
        values: &[(String, String)],
        pool: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m
                .client()?
                .set_instance_profile_model(profile, model, values, pool),
        }
    }

    /// The node's models folder the manager names (`ModelsDir()`): `""` when none is set.
    pub fn models_dir(&self) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.models_dir(),
        }
    }

    /// The file `name` the manager holds, as it answers it (`None` when it holds none).
    pub fn read_file(
        &self,
        name: &str,
    ) -> Result<Option<pai_core::client::ManagerFile>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.read_file(name),
        }
    }

    /// Writes `contents` to the file `name` when the manager still holds `expected` there.
    pub fn write_file_if(
        &self,
        name: &str,
        contents: &str,
        expected: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.write_file_if(name, contents, expected),
        }
    }

    /// Creates the server profile `name` of `engine`, or a copy of `from`; answers the id the manager drew.
    pub fn create_server_profile_named(
        &self,
        engine: &str,
        name: &str,
        from: &str,
    ) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.create_server_profile_named(engine, name, from),
        }
    }

    /// Removes the server profile `profile` of `engine`.
    pub fn delete_server_profile(&self, engine: &str, profile: &str) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.delete_server_profile(engine, profile),
        }
    }

    /// Creates the model profile `name` of `engine` with `values`, or a copy of `from`; answers its id.
    pub fn create_model_profile_in_engine(
        &self,
        engine: &str,
        name: &str,
        from: &str,
        values: &[(String, String)],
    ) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m
                .client()?
                .create_model_profile_in_engine(engine, name, from, values),
        }
    }

    /// Creates the instance of `instance_profile` labelled `label` on `hostname` and `port` (0 draws
    /// one); answers its id and the port it listens on.
    pub fn create_instance(
        &self,
        engine: &str,
        instance_profile: &str,
        label: &str,
        hostname: &str,
        port: u16,
    ) -> Result<(String, u16), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => {
                m.client()?
                    .create_instance(engine, instance_profile, label, hostname, port)
            }
        }
    }

    /// The instances of the manager's record, each with its label, the instance
    /// profile it runs, its address and its convergence states (IP7e). `Direct`
    /// has no record: its one instance is the per-user server profile.
    pub fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.instances(),
        }
    }

    /// Instance `id`'s state. `Direct` has no manager to ask.
    pub fn instance_status(&self, id: &str) -> Result<InstanceState, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.status(id),
        }
    }

    /// BLs4: the reason of instance `id`'s failed run, for a caller with
    /// `control`. `Direct` has no manager, so there is nothing to ask; the
    /// manager answers no reason for a unit that is not failed, so the caller
    /// reads the reason of one row at a time without asking the state first.
    pub fn instance_failure(
        &self,
        id: &str,
    ) -> Result<Option<pai_core::unit_failure::FailureReason>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.instance_failure(id),
        }
    }

    /// The whole text of the record that holds instance `id`'s section, as the
    /// manager answers it: Strata's for a Strata instance, `instances.ini`
    /// otherwise. It is the revision [`Self::set_instance_address`] of this
    /// moment sends, and the text the address verb takes the host or the port
    /// the caller left out from (IP7e).
    pub fn instances_record(&self, id: &str) -> Result<String, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => {
                let client = m.client()?;
                let strata = client
                    .instances()?
                    .iter()
                    .any(|row| row.id == id && row.engine == "strata");
                let name = if strata {
                    "strata/instances.ini"
                } else {
                    "instances.ini"
                };
                Ok(client.read_file(name)?.map_or_else(String::new, |f| f.text))
            }
        }
    }

    /// Point the instance `instance` at the instance profile `profile`:
    /// `profile` is a name the pool has, its text read first and sent back as
    /// `pool`, so a pool that moved under the caller is the manager's
    /// `Changed`, never an overwrite (IP7e). Answers what the switch
    /// re-rendered.
    pub fn set_instance_profile(
        &self,
        instance: &str,
        profile: &str,
        pool: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.set_instance_profile(instance, profile, pool),
        }
    }

    /// Set the address of the instance `instance`: `host` and `port` are the
    /// text to send (the empty host takes the record's `Hostname` away), and
    /// `record` is the text [`Self::instances_record`] just read, so a record
    /// that moved under the caller is the manager's `Changed` (IP7e). Answers
    /// what the write re-rendered.
    pub fn set_instance_address(
        &self,
        instance: &str,
        host: &str,
        port: &str,
        record: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m
                .client()?
                .set_instance_address(instance, host, port, record),
        }
    }

    /// Set the bind choice and the port of the instance `instance` (BL5,
    /// ARCHITECTURE.md "Bind addresses as a choice, and a dynamic port"):
    /// `bind` the choice's text, `port` the port as text (the manager ignores
    /// it when `dynamic`), and `record` the text [`Self::instances_record`]
    /// just read, so a record that moved under the caller is the manager's
    /// `Changed`. Answers what the write re-rendered.
    pub fn set_instance_bind(
        &self,
        instance: &str,
        bind: &str,
        port: &str,
        dynamic: bool,
        record: &str,
    ) -> Result<Affected, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m
                .client()?
                .set_instance_bind(instance, bind, port, dynamic, record),
        }
    }

    /// Set the exclusive group of the instance `instance`; blank removes it.
    pub fn set_instance_group(&self, instance: &str, group: &str) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.set_instance_group(instance, group),
        }
    }

    /// Mark the instance `instance` as one the gateway may start, or remove the mark.
    pub fn set_instance_gateway_start(&self, instance: &str, on: bool) -> Result<(), ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.set_instance_gateway_start(instance, on),
        }
    }

    /// The machine's interfaces with their classed addresses (BL5), as the
    /// manager lists them: the names a bind choice may hold.
    pub fn node_interfaces(&self) -> Result<Vec<pai_core::bind::NodeInterface>, ClientError> {
        match self {
            Backend::Direct => Err(ClientError::Unavailable),
            Backend::Manager(m) => m.client()?.node_interfaces(),
        }
    }
}

/// Whether `pai` starts llama-server when it launches, under backend
/// `kind` with settings.ini's `StartServerOnLaunch` at `setting`. Under the
/// manager the OS starts the instance at boot, so never.
pub fn start_at_launch(kind: Kind, setting: bool) -> bool {
    kind == Kind::Direct && setting
}

/// Whether a save leaves an unset ModelsDir and StateDir unset in the file
/// (`server_cfg::render_for`) under `kind` on `os`: only the manager on
/// Windows and Linux, whose instances then use the engine's folders
/// (`launch::with_instance_defaults`: under `%ProgramData%\llama.cpp` on
/// Windows, the service user's home on Linux), not the saving user's home,
/// which their accounts cannot read. Elsewhere both are written resolved,
/// as before.
pub fn dirs_left_unset(kind: Kind, os: Os) -> bool {
    kind == Kind::Manager && matches!(os, Os::Windows | Os::Linux)
}

/// Whether the address is the instance's record's, not a key of the server
/// profile (IP7e, ARCHITECTURE.md "Commands and their manager methods"): under
/// the manager `Hostname` and `Port` of a server profile are retired, the
/// address is `pai instance address` writing the instance's section, and
/// `server show` shows the record's. `Direct` (macOS) keeps the per-user file
/// and its two keys as today.
pub fn address_in_record(kind: Kind) -> bool {
    kind == Kind::Manager
}

/// Whether a model profile has a switch under `kind` (IP7f, ARCHITECTURE.md
/// "Commands and their manager methods"): `Direct` (macOS) keeps the per-user
/// pair `models.ini` and `models.ini.disabled` and moves a section between
/// them, so `pai model-profile enable|disable` and the list's switched-off
/// mark are its words. Under the manager the pool is one file, the manager
/// refuses the switched-off file, and every one of these is retired.
pub fn profile_has_switch(kind: Kind) -> bool {
    kind == Kind::Direct
}

/// Where the instance's log is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogSource {
    /// A file: the per-user one `Direct` writes (`paths::server_log`), rotated
    /// by `runstate` (`LogRotate`, `LogRotateKb`), or the Windows service's
    /// (`paths::instance_log`).
    File(PathBuf),
    /// The journal of the instance's systemd unit, read with `journalctl`;
    /// journald rotates it.
    Journal { unit: String },
    /// The engine of the instance could not be read (S7b): the reason, reported as the
    /// log's read failure, so no unit is guessed.
    Unreadable { reason: String },
}

impl Backend {
    /// Which backend this is, without its connection.
    pub fn kind(&self) -> Kind {
        match self {
            Backend::Direct => Kind::Direct,
            Backend::Manager(_) => Kind::Manager,
        }
    }

    /// The instance this backend acts on: the one the command chose, else the
    /// one it was made for; `Direct` has only `default`.
    pub fn instance_id(&self) -> String {
        match self {
            Backend::Direct => INSTANCE.to_string(),
            Backend::Manager(m) => m.instance_id(),
        }
    }

    /// Where the Log window reads the instance's log: `log_source_for` this
    /// backend's kind on this OS (no call to the manager).
    pub fn log_source(&self) -> LogSource {
        log_source_of(self.kind(), Os::current(), &self.instance_id())
    }

    /// Whether `LogRotate` and `LogRotateKb` apply: only on `Direct`; under the
    /// manager journald or the service handles the log.
    pub fn rotates_log_file(&self) -> bool {
        matches!(self, Backend::Direct)
    }
}

/// The systemd unit of the instance, as the manager names it.
pub fn instance_unit() -> String {
    instance_unit_of(INSTANCE)
}

/// The systemd unit of instance `id`.
pub fn instance_unit_of(id: &str) -> String {
    format!("llama.cpp@{id}.service")
}

/// The arguments after `journalctl` that follow `unit`'s journal, starting
/// with its last `lines` entries.
pub fn journalctl_args(unit: &str, lines: usize) -> Vec<String> {
    [
        "-u",
        unit,
        "-f",
        "-n",
        &lines.to_string(),
        "-o",
        "cat",
        "--no-pager",
    ]
    .map(String::from)
    .to_vec()
}

/// `journalctl` with `args`, stdin closed and both output streams piped; not
/// spawned.
pub fn journalctl_command(args: &[String]) -> std::process::Command {
    use std::process::Stdio;
    let mut cmd = std::process::Command::new("journalctl");
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// Spawns the journal reader with these arguments; the child's stdout and
/// stderr are piped.
pub type JournalSpawn = dyn Fn(&[String]) -> std::io::Result<std::process::Child> + Send + Sync;

/// The spawner the Log window uses: `journalctl_command(args).spawn()`. In a
/// test build one that spawns nothing and fails, so no test reads the real
/// journal.
pub fn journal_spawner() -> &'static JournalSpawn {
    #[cfg(any(test, feature = "test-support"))]
    return &|_: &[String]| {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "a test build reads no journal",
        ))
    };
    #[cfg(not(any(test, feature = "test-support")))]
    &|args: &[String]| journalctl_command(args).spawn()
}

/// Whether journalctl's stderr says the user may not read the system journal.
pub fn journal_access_denied(stderr: &str) -> bool {
    stderr.contains("Hint: You are currently not seeing messages from")
        || stderr.contains("No journal files were opened due to insufficient permissions")
}

/// Runs the journal reader once with these arguments, to its exit, and
/// returns what it printed (`journalctl_command(args).output()`).
pub type JournalRun = dyn Fn(&[String]) -> std::io::Result<std::process::Output> + Send + Sync;

/// The one-shot runner `Backend::log_text` uses. In a test build one that
/// runs nothing and fails, so no test reads the real journal.
pub fn journal_runner() -> &'static JournalRun {
    #[cfg(any(test, feature = "test-support"))]
    return &|_: &[String]| {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "a test build reads no journal",
        ))
    };
    #[cfg(not(any(test, feature = "test-support")))]
    &|args: &[String]| journalctl_command(args).output()
}

/// The arguments after `journalctl` that print `unit`'s last `lines` entries
/// once (no `-f`), only those on or after `since` when given.
pub fn journalctl_once_args(
    unit: &str,
    lines: usize,
    since: Option<std::time::SystemTime>,
) -> Vec<String> {
    let mut args = [
        "-u",
        unit,
        "-o",
        "cat",
        "--no-pager",
        "-n",
        &lines.to_string(),
    ]
    .map(String::from)
    .to_vec();
    if let Some(since) = since {
        let secs = since
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        args.push("--since".into());
        args.push(format!("@{secs}"));
    }
    args
}

/// The end of `bytes`, at most `max` of them, starting at a line start.
fn tail_lines(bytes: &[u8], max: usize) -> &[u8] {
    if bytes.len() <= max {
        return bytes;
    }
    let start = bytes.len() - max;
    if bytes[start - 1] == b'\n' {
        return &bytes[start..];
    }
    match bytes[start..].iter().position(|&b| b == b'\n') {
        Some(i) => &bytes[start + i + 1..],
        None => &[],
    }
}

/// The last `max_bytes` (at most) of the log `source` holds, from a line
/// start; a journal is read once through `run`.
pub fn read_log(
    source: &LogSource,
    since: Option<std::time::SystemTime>,
    max_bytes: usize,
    run: &JournalRun,
) -> Result<String, String> {
    match source {
        LogSource::File(path) => read_log_file(path, since, max_bytes).map_err(|e| e.to_string()),
        LogSource::Unreadable { reason } => Err(strings::fill("log-journal-failed", &[reason])),
        LogSource::Journal { unit } => {
            let out = run(&journalctl_once_args(unit, max_bytes, since))
                .map_err(|e| strings::fill("log-journal-failed", &[&e]))?;
            let stderr = String::from_utf8_lossy(&out.stderr);
            if journal_access_denied(&stderr) {
                return Err(strings::t("log-journal-denied"));
            }
            if !out.status.success() {
                let why = stderr
                    .lines()
                    .map(str::trim)
                    .rfind(|l| !l.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| out.status.to_string());
                return Err(strings::fill("log-journal-failed", &[&why]));
            }
            Ok(String::from_utf8_lossy(tail_lines(&out.stdout, max_bytes)).into_owned())
        }
    }
}

/// `read_log` of a file: missing, or last written before `since`, is empty.
fn read_log_file(
    path: &Path,
    since: Option<std::time::SystemTime>,
    max_bytes: usize,
) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = match std::fs::File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        other => other?,
    };
    let meta = file.metadata()?;
    if let Some(since) = since {
        if meta.modified()? < since {
            return Ok(String::new());
        }
    }
    // One byte more than the bound: it tells whether the window starts at a line.
    let window = max_bytes.saturating_add(1) as u64;
    file.seek(SeekFrom::Start(meta.len().saturating_sub(window)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(tail_lines(&bytes, max_bytes)).into_owned())
}

impl Backend {
    /// The end of the log this backend's instance writes: `read_log` of
    /// `log_source()` through `journal_runner()`.
    pub fn log_text(
        &self,
        since: Option<std::time::SystemTime>,
        max_bytes: usize,
    ) -> Result<String, String> {
        read_log(&self.log_source(), since, max_bytes, journal_runner())
    }
}

/// The sections of the file as `backend()` reads it; none when it is missing
/// or cannot be read.
pub fn read_sections(file: ConfigFile) -> Vec<crate::ini::Section> {
    backend()
        .read_config(file)
        .ok()
        .flatten()
        .map(|t| crate::ini::parse_sections(&t))
        .unwrap_or_default()
}

/// The keys of one section of the file (named case-insensitively), as
/// `ini::read_section` reads a file: empty when it is not there.
pub fn read_section(file: ConfigFile, section: &str) -> std::collections::BTreeMap<String, String> {
    read_sections(file)
        .into_iter()
        .find(|s| s.id.eq_ignore_ascii_case(section))
        .map(|s| s.keys)
        .unwrap_or_default()
}

/// The connection the manager backend makes: the system bus on Linux, the
/// named pipe on Windows, except in a test build or under the test redirect
/// (`PRIVATE_AI_DATA_ROOT` set), where it is `Unavailable` without dialing
/// anything. macOS has no manager.
// Reached only from a shipped build's `backend()`: a test build takes the fake.
#[cfg_attr(all(not(test), feature = "test-support"), allow(dead_code))]
pub(crate) fn system_connect() -> Result<Client, ClientError> {
    if cfg!(any(test, feature = "test-support"))
        || std::env::var_os("PRIVATE_AI_DATA_ROOT").is_some()
    {
        return Err(ClientError::Unavailable);
    }
    #[cfg(target_os = "linux")]
    {
        pai_core::client::dbus::DbusClient::connect_system().map(|c| Box::new(c) as Client)
    }
    #[cfg(windows)]
    {
        pai_core::client::pipe::connect().map(|c| Box::new(c) as Client)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        Err(ClientError::Unavailable)
    }
}

/// A new backend of this OS: the manager on Linux and Windows, `Direct` on
/// macOS.
// Reached only from a shipped build's `backend()`: a test build takes the fake.
#[cfg_attr(all(not(test), feature = "test-support"), allow(dead_code))]
pub(crate) fn os_backend() -> Backend {
    os_backend_for(Os::current())
}

/// The OSes the backend choice tells apart, so the choice of every OS is a
/// pure function tested on Linux.
// `MacOs` is the OS's name, not the enum's repeated.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
    MacOs,
}

impl Os {
    /// The OS this crate is built for.
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
}

/// Which backend runs llama-server, without its connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Direct,
    Manager,
}

/// The backend kind of `os`.
pub fn backend_kind(os: Os) -> Kind {
    match os {
        Os::Linux | Os::Windows => Kind::Manager,
        Os::MacOs => Kind::Direct,
    }
}

/// Whether this process must save the slot snapshots before it asks the
/// instance to stop. `Direct` runs llama-server itself and kills it, so the
/// save is the client's; under the manager the instance saves at its own stop
/// (the unit's `ExecStop=`, the service's `Stop`), and a second save would
/// write the same gigabytes twice.
pub fn client_saves_snapshots(backend: &Backend) -> bool {
    matches!(backend, Backend::Direct)
}

/// A new backend of `os`: the manager over `system_connect`, or `Direct`.
// Reached only from a shipped build's `backend()`: a test build takes the fake.
#[cfg_attr(all(not(test), feature = "test-support"), allow(dead_code))]
pub(crate) fn os_backend_for(os: Os) -> Backend {
    match backend_kind(os) {
        Kind::Manager => Backend::Manager(ManagerBackend::new(Box::new(system_connect))),
        Kind::Direct => Backend::Direct,
    }
}

/// Where the Log window reads the instance's log under `kind` on `os`.
pub fn log_source_for(kind: Kind, os: Os) -> LogSource {
    log_source_of(kind, os, INSTANCE)
}

/// Where the Log window reads instance `id`'s log under `kind` on `os`. The
/// id comes from the manager's record, so it is a valid instance id.
fn log_source_of(kind: Kind, os: Os, id: &str) -> LogSource {
    match (kind, os) {
        (Kind::Manager, Os::Linux) => {
            // An id the record may not hold is refused before the record is read or a unit built.
            if !pai_core::paths::valid_instance_id(id) {
                return LogSource::Unreadable {
                    reason: strings::t("client-invalid-id"),
                };
            }
            match instance_engine(id) {
                Ok(engine) => LogSource::Journal {
                    unit: engine.unit(id),
                },
                Err(e) => LogSource::Unreadable {
                    reason: e.to_string(),
                },
            }
        }
        (Kind::Manager, _) => {
            LogSource::File(crate::paths::instance_log(id).expect("the instance id is valid"))
        }
        (Kind::Direct, _) => LogSource::File(crate::paths::server_log()),
    }
}

/// The strings key of the Settings tab's note saying why `LogRotate` and
/// `LogRotateKb` do not apply under the manager on `os`.
pub fn log_rotate_note_key(os: Os) -> &'static str {
    match os {
        Os::Linux => strings::key("log-rotate-journald"),
        _ => strings::key("log-rotate-service"),
    }
}

/// The endpoint of the chosen instance, host and port from one read: its record
/// row's under the manager (the row's hostname mapped by `dial_host`), the server
/// file's `Hostname` and `Port` under `Direct`. A row that cannot be read is an
/// error, never the profile's port or the default.
pub fn reach() -> Result<pai_core::http::Endpoint, String> {
    let b = backend();
    match b {
        Backend::Direct => {
            let cfg = crate::server_cfg::load().unwrap_or_default();
            let port =
                u16::try_from(cfg.port_or_default()).map_err(|_| strings::t("invalid-port"))?;
            Ok(pai_core::http::Endpoint {
                host: pai_core::http::dial_host(&cfg.hostname_or_default()),
                port,
            })
        }
        Backend::Manager(_) => {
            let id = b.instance_id();
            let unreadable =
                |why: String| strings::fill("instance-address-unreadable", &[&id, &why]);
            b.instances()
                .map_err(|e| unreadable(e.text()))?
                .into_iter()
                .find(|i| i.id == id)
                .map(|row| pai_core::http::Endpoint {
                    host: pai_core::http::dial_host(row.hostname.as_deref().unwrap_or_default()),
                    port: row.port,
                })
                .ok_or_else(|| unreadable(strings::t("client-no-instance")))
        }
    }
}

/// The backend of this OS: the manager on Linux and Windows, `Direct` on
/// macOS. In a test binary, the one `fake::scoped` set on this thread, else
/// `fake::default_backend()`.
pub fn backend() -> &'static Backend {
    #[cfg(any(test, feature = "test-support"))]
    return fake::current();
    #[cfg(not(any(test, feature = "test-support")))]
    {
        static BACKEND: std::sync::OnceLock<Backend> = std::sync::OnceLock::new();
        BACKEND.get_or_init(os_backend)
    }
}

/// A recording [`ManagerClient`] for the tests of this seam and its callers.
#[cfg(any(test, feature = "test-support"))]
pub mod fake {
    use pai_core::client::{
        Affected, ClientError, InstanceInfo, InstanceProfileInfo, InstanceState, ManagerClient,
        ManagerFile, ModelProfileSource, ProfileName,
    };
    use std::sync::{Arc, Mutex};

    /// One log shared by the fake and whatever else a test records (the
    /// llama-server stub), so the order of the two can be checked.
    pub type Log = Arc<Mutex<Vec<String>>>;

    pub fn log() -> Log {
        Arc::new(Mutex::new(Vec::new()))
    }

    /// What the fake was asked, `"<method> <id>"`, status probes, file
    /// reads and start-at-boot reads left out.
    pub fn actions(log: &Log) -> Vec<String> {
        log.lock()
            .unwrap()
            .iter()
            .filter(|e| {
                !e.starts_with("status ")
                    && !e.starts_with("read_file ")
                    && !e.starts_with("boot_enabled ")
                    && !e.starts_with("models_dir ")
            })
            .cloned()
            .collect()
    }

    /// The Shadow the instance profile `profile` holds of the model `model`,
    /// found by its `same-as` in the pool text the profile answers: the id the
    /// manager drew for the entry (STEP 31), never the model's id. `None` when
    /// the profile holds no Shadow of it.
    pub fn shadow_of(
        profiles: &Arc<Mutex<Vec<InstanceProfileInfo>>>,
        profile: &str,
        model: &str,
    ) -> Option<String> {
        let profiles = profiles.lock().unwrap();
        let p = profiles.iter().find(|p| p.id == profile)?;
        pai_core::instance_profiles::shadows_of(&p.revision, model)
            .into_iter()
            .find(|(owner, _)| owner == profile)
            .map(|(_, shadow)| shadow)
    }

    /// NB9c: the manager's record of the model profiles' neutral keys, by the
    /// name `read_file` and `write_file` know it.
    pub const RECORD_FILE: &str = "model-profiles.ini";

    /// NB9c: the llama.cpp profile of [`MIGRATED_RECORD`] and its form, and
    /// the id of the record's profile that is on Strata alone.
    pub const MIGRATED_ID: &str = "1a2b3c4d";
    pub const MIGRATED_NAME: &str = "Qwen3.8-27B";
    pub const STRATA_ONLY_SECTION: &str =
        "[5e1a6831]\ndisplay-name = Strata only\ntemperature = 0.2\ntop-k = 40\n";

    /// NB9c: `models.ini` on a migrated node: no name and no neutral key.
    pub const MIGRATED_FORM: &str = "[1a2b3c4d]\nmodel = /models/q.gguf\nspec-draft-n-max = 4\n";

    /// NB9c: the record beside [`MIGRATED_FORM`], every neutral key set on the
    /// llama.cpp profile, and [`STRATA_ONLY_SECTION`] after it.
    pub const MIGRATED_RECORD: &str = "[1a2b3c4d]\ndisplay-name = Qwen3.8-27B\n\
        temperature = 0.6\ntop-k = 20\ntop-p = 0.9\nmin-p = 0.05\npresence-penalty = 0.5\n\
        repetition-penalty = 1.1\nreasoning-effort = high\n\n\
        [5e1a6831]\ndisplay-name = Strata only\ntemperature = 0.2\ntop-k = 40\n";

    /// What a write that keeps the manager's API key is logged with, after
    /// its name: `"write_file <name> keep_api_key"`.
    pub const KEEP_API_KEY: &str = "keep_api_key";

    /// The writes the fake was asked for, `"write_file <name>"` (with
    /// [`KEEP_API_KEY`] after it when the write keeps the manager's API key),
    /// in order.
    pub fn writes(log: &Log) -> Vec<String> {
        log.lock()
            .unwrap()
            .iter()
            .filter(|e| e.starts_with("write_file "))
            .cloned()
            .collect()
    }

    /// The manager's files as the fake holds them, by name; shared out so a
    /// test reads them after the fake moved into a backend.
    pub type Files = Arc<Mutex<std::collections::BTreeMap<String, String>>>;

    /// One call that writes a set of keys, in order: the two names the call
    /// carries (the model profile, and beside it the profile it copies or the
    /// instance profile the entry belongs to) and the keys.
    pub type KeyWrite = (String, String, Vec<(String, String)>);

    /// The manager as the tests need it: a state that start, stop and restart
    /// move (a stop goes through `Deactivating` once, as systemd's does), and
    /// optional failures.
    pub struct FakeClient {
        pub log: Log,
        /// The states `status` answers, the last one repeated.
        states: Mutex<Vec<InstanceState>>,
        /// What start, stop and restart fail with.
        pub fail_actions: Option<ClientError>,
        /// Runs at each start, stop and restart: what changes while a run is on.
        pub on_action: Option<Box<dyn Fn() + Send + Sync>>,
        /// What status fails with.
        pub fail_status: Option<ClientError>,
        /// The instances `instances()` answers. The default is the manager of
        /// the files these tests name: `default`, running the server profile
        /// `default`.
        pub instances: Vec<InstanceInfo>,
        /// What `instances()` fails with (an older manager, no connection).
        pub fail_instances: Option<ClientError>,
        /// The files `read_file` answers and `write_file` replaces.
        pub files: Files,
        /// What read_file fails with.
        pub fail_read: Option<ClientError>,
        /// NB9c: what read_file fails with for one file name only.
        pub fail_read_of: std::collections::BTreeMap<String, ClientError>,
        /// Whether read_file says the API key was withheld from an instance
        /// file (`server@<id>.ini`), as the manager does for a caller who may
        /// not configure. The text is answered as held: a test holds the
        /// blanked text the manager would send. Shared out so a test changes
        /// it after the fake moved into a backend.
        pub withhold: Arc<Mutex<bool>>,
        /// What write_file fails with (the file is then left as it was).
        pub fail_write: Option<ClientError>,
        /// What write_file fails with for one file name only, the others
        /// written: a refusal in the middle of several writes.
        pub fail_write_of: std::collections::BTreeMap<String, ClientError>,
        /// Whether the instance starts at boot; shared out so a test reads
        /// it after the fake moved into a backend.
        pub boot: Arc<Mutex<bool>>,
        /// What boot_enabled fails with.
        pub fail_boot: Option<ClientError>,
        /// What set_boot_enabled fails with (the state is then left as it was).
        pub fail_set_boot: Option<ClientError>,
        /// The instance profiles `instance_profiles()` and `instance_profile()`
        /// answer; shared out so a test reads them after the fake moved into a
        /// backend.
        pub profiles: Arc<Mutex<Vec<InstanceProfileInfo>>>,
        /// The `create_model_profile` calls, in order: the id, the source
        /// profile and the source's keys; shared out so a test reads them
        /// after the fake moved into a backend.
        pub created: Arc<Mutex<Vec<KeyWrite>>>,
        /// The `set_instance_profile_model` calls, in order: the profile, the
        /// model and the entry's keys; shared out so a test reads them after
        /// the fake moved into a backend.
        pub entries_set: Arc<Mutex<Vec<KeyWrite>>>,
        /// The Shadow adds asked, as (profile, model, the name sent) (STEP 31).
        pub shadow_names: Arc<Mutex<Vec<(String, String, String)>>>,
        /// The rows `profile_names` answers (V4a); shared out.
        pub names: Arc<Mutex<Vec<ProfileName>>>,
        /// S7m2: the rows `server_profiles` answers, with their engine.
        pub servers: Arc<Mutex<Vec<pai_core::client::ServerProfileInfo>>>,
        /// What create_model_profile fails with (the call is recorded, nothing
        /// is kept).
        pub fail_create_model: Option<ClientError>,
        /// What add_instance_profile_model fails with (the entry is not added).
        pub fail_add_model: Option<ClientError>,
        /// What set_instance_profile_model fails with (no keys are kept).
        pub fail_set_entry: Option<ClientError>,
        /// What `models_dir()` answers (F3a); `""` is no answer.
        pub models_dir: Result<String, ClientError>,
    }

    impl FakeClient {
        pub fn new(log: &Log, state: InstanceState) -> FakeClient {
            FakeClient {
                log: log.clone(),
                states: Mutex::new(vec![state]),
                fail_actions: None,
                on_action: None,
                fail_status: None,
                instances: vec![InstanceInfo {
                    urls: Vec::new(),
                    bind: String::new(),
                    dynamic_port: false,
                    id: "default".into(),
                    engine: "llama.cpp".into(),
                    server_profile: Some("default".into()),
                    port: 0,
                    profile_tags: vec![],
                    instance_tags: vec![],
                    label: None,
                    converged: true,
                    reason: None,
                    pending_restart: false,
                    instance_profile: None,
                    hostname: None,
                    display: String::new(),
                    ..Default::default()
                }],
                fail_instances: None,
                files: Files::default(),
                fail_read: None,
                fail_read_of: Default::default(),
                withhold: Arc::new(Mutex::new(false)),
                fail_write: None,
                fail_write_of: Default::default(),
                boot: Arc::new(Mutex::new(false)),
                fail_boot: None,
                fail_set_boot: None,
                profiles: Arc::new(Mutex::new(vec![])),
                created: Arc::new(Mutex::new(vec![])),
                entries_set: Arc::new(Mutex::new(vec![])),
                shadow_names: Arc::new(Mutex::new(vec![])),
                fail_create_model: None,
                fail_add_model: None,
                fail_set_entry: None,
                models_dir: Ok(String::new()),
                names: Arc::new(Mutex::new(vec![])),
                servers: Arc::new(Mutex::new(vec![])),
            }
        }

        /// S7m2: the fake with the rows `server_profiles` answers, each with its engine.
        pub fn with_servers(self, rows: Vec<pai_core::client::ServerProfileInfo>) -> FakeClient {
            *self.servers.lock().unwrap() = rows;
            self
        }

        /// The fake with the profile rows `profile_names` answers (V4a).
        pub fn with_names(self, rows: Vec<ProfileName>) -> FakeClient {
            *self.names.lock().unwrap() = rows;
            self
        }

        /// The fake with the instance profile `id` running the server profile
        /// `server_profile`, its file text answered as `revision`.
        pub fn with_profile(self, id: &str, server_profile: &str, revision: &str) -> FakeClient {
            self.profiles.lock().unwrap().push(InstanceProfileInfo {
                id: id.to_string(),
                server_profile: server_profile.to_string(),
                entries: vec![],
                revision: revision.to_string(),
            });
            self
        }

        /// The fake with the instance profile `id` running `server_profile` and
        /// listing `models` as entries: the state a finished hand-over leaves,
        /// which is what the offer reads and what the manager's
        /// `add_instance_profile_model` refuses a repeat of.
        pub fn with_profile_entries(
            self,
            id: &str,
            server_profile: &str,
            models: &[&str],
        ) -> FakeClient {
            self.profiles.lock().unwrap().push(InstanceProfileInfo {
                id: id.to_string(),
                server_profile: server_profile.to_string(),
                entries: models.iter().map(|m| m.to_string()).collect(),
                revision: String::new(),
            });
            self
        }

        /// The fake with the instance profile `id` holding the Shadow `drawn` of
        /// the model `model`, the entry keyed by its drawn id with `same-as`
        /// naming the model, and holding `keys`, its pool text as the revision.
        pub fn with_shadow(
            self,
            id: &str,
            server_profile: &str,
            drawn: &str,
            model: &str,
            keys: &[(&str, &str)],
        ) -> FakeClient {
            let keys: Vec<(String, String)> = keys
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            let mut profiles = self.profiles.lock().unwrap();
            match profiles.iter_mut().find(|p| p.id == id) {
                Some(p) => put_shadow(p, drawn, model, &keys),
                None => {
                    profiles.push(InstanceProfileInfo {
                        id: id.to_string(),
                        server_profile: server_profile.to_string(),
                        entries: vec![],
                        revision: String::new(),
                    });
                    let p = profiles.last_mut().expect("the profile just pushed");
                    put_shadow(p, drawn, model, &keys);
                }
            }
            drop(profiles);
            self
        }

        /// The fake with the instance profile `id` listing `model` as an entry
        /// that holds `keys`, its section in the pool text answered as the
        /// revision (what `GetInstanceProfile` answers, so a client reads the
        /// entry's keys out of it): an entry the user may have edited.
        pub fn with_profile_entry_keys(
            self,
            id: &str,
            server_profile: &str,
            model: &str,
            keys: &[(&str, &str)],
        ) -> FakeClient {
            let keys: Vec<(String, String)> = keys
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            self.profiles.lock().unwrap().push(InstanceProfileInfo {
                id: id.to_string(),
                server_profile: server_profile.to_string(),
                entries: vec![model.to_string()],
                revision: pai_core::instance_profiles::set_entry_keys("", id, model, &keys),
            });
            self
        }

        /// The fake with the manager's file `name` holding `text`.
        pub fn with_file(self, name: &str, text: &str) -> FakeClient {
            self.files
                .lock()
                .unwrap()
                .insert(name.to_string(), text.to_string());
            self
        }

        /// NB9c: the fake of a migrated node: [`MIGRATED_FORM`] in
        /// `models.ini` beside [`MIGRATED_RECORD`].
        pub fn migrated(self) -> FakeClient {
            self.with_file("models.ini", MIGRATED_FORM)
                .with_file(RECORD_FILE, MIGRATED_RECORD)
        }

        /// The fake whose `instances()` answers one instance: `id` running the
        /// server profile `server_profile` on `port`.
        pub fn with_instance(mut self, id: &str, server_profile: &str, port: u16) -> FakeClient {
            self.instances = vec![InstanceInfo {
                urls: Vec::new(),
                bind: String::new(),
                dynamic_port: false,
                id: id.into(),
                engine: "llama.cpp".into(),
                server_profile: Some(server_profile.into()),
                port,
                profile_tags: vec![],
                instance_tags: vec![],
                label: None,
                converged: true,
                reason: None,
                pending_restart: false,
                instance_profile: None,
                hostname: None,
                display: String::new(),
                ..Default::default()
            }];
            self
        }

        fn record(&self, method: &str, id: &str) {
            self.log.lock().unwrap().push(format!("{method} {id}"));
        }

        fn act(&self, method: &str, id: &str, then: Vec<InstanceState>) -> Result<(), ClientError> {
            self.record(method, id);
            if let Some(hook) = &self.on_action {
                hook();
            }
            if let Some(e) = &self.fail_actions {
                return Err(e.clone());
            }
            *self.states.lock().unwrap() = then;
            Ok(())
        }
    }

    impl ManagerClient for FakeClient {
        fn models_dir(&self) -> Result<String, ClientError> {
            self.record("models_dir", "");
            self.models_dir.clone()
        }
        fn list_instances(&self) -> Result<Vec<String>, ClientError> {
            self.record("list_instances", "");
            Ok(vec!["default".into()])
        }
        fn status(&self, id: &str) -> Result<InstanceState, ClientError> {
            self.record("status", id);
            if let Some(e) = &self.fail_status {
                return Err(e.clone());
            }
            let mut states = self.states.lock().unwrap();
            Ok(if states.len() > 1 {
                states.remove(0)
            } else {
                states[0].clone()
            })
        }
        fn start(&self, id: &str) -> Result<(), ClientError> {
            self.act("start", id, vec![InstanceState::Active])
        }
        fn stop(&self, id: &str) -> Result<(), ClientError> {
            self.act(
                "stop",
                id,
                vec![InstanceState::Deactivating, InstanceState::Inactive],
            )
        }
        fn restart(&self, id: &str) -> Result<(), ClientError> {
            self.act("restart", id, vec![InstanceState::Active])
        }
        /// The instances. Deliberately not recorded in the log: the log pins
        /// the actions and the file names, and a listing read is neither.
        fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
            if let Some(e) = &self.fail_instances {
                return Err(e.clone());
            }
            Ok(self.instances.clone())
        }
        fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
            self.record("read_file", name);
            if !manager_serves(name) {
                return Err(ClientError::BadFileName);
            }
            if let Some(e) = self.fail_read.as_ref().or(self.fail_read_of.get(name)) {
                return Err(e.clone());
            }
            Ok(self
                .files
                .lock()
                .unwrap()
                .get(name)
                .map(|text| ManagerFile {
                    text: text.clone(),
                    withheld: *self.withhold.lock().unwrap() && name.starts_with("server@"),
                }))
        }
        fn write_file(
            &self,
            name: &str,
            contents: &str,
            keep_api_key: bool,
        ) -> Result<(), ClientError> {
            if keep_api_key {
                self.record("write_file", &format!("{name} {KEEP_API_KEY}"));
            } else {
                self.record("write_file", name);
            }
            if let Some(e) = self.fail_write.as_ref().or(self.fail_write_of.get(name)) {
                return Err(e.clone());
            }
            // NB5: with the record the manager holds a form to no neutral key
            // and no old spelling, and the record to the neutral keys alone.
            let migrated = self.files.lock().unwrap().contains_key(RECORD_FILE);
            if migrated && name == "models.ini" {
                pai_core::model_pool::check_form(pai_core::engine::Engine::LlamaCpp, contents)
                    .map_err(ClientError::Invalid)?;
            }
            if name == RECORD_FILE {
                pai_core::model_pool::check_record(contents).map_err(ClientError::Invalid)?;
            }
            self.files
                .lock()
                .unwrap()
                .insert(name.to_string(), contents.to_string());
            Ok(())
        }
        /// The delete is recorded; the files are left as they are (the
        /// manager's own delete is pinned in its crate).
        fn delete_model_profile(&self, profile: &str) -> Result<Affected, ClientError> {
            self.record("delete_model_profile", profile);
            Ok(Affected::default())
        }
        /// No profile of this fake names a file that exists.
        fn linked_files(
            &self,
            _: &str,
        ) -> Result<Vec<pai_core::client::LinkedFileRow>, ClientError> {
            Ok(Vec::new())
        }
        fn boot_enabled(&self, id: &str) -> Result<bool, ClientError> {
            self.record("boot_enabled", id);
            if let Some(e) = &self.fail_boot {
                return Err(e.clone());
            }
            Ok(*self.boot.lock().unwrap())
        }
        fn set_boot_enabled(&self, id: &str, enabled: bool) -> Result<(), ClientError> {
            let on = if enabled { "on" } else { "off" };
            self.record("set_boot_enabled", &format!("{id} {on}"));
            if let Some(e) = &self.fail_set_boot {
                return Err(e.clone());
            }
            *self.boot.lock().unwrap() = enabled;
            Ok(())
        }
        fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
            Err(ClientError::Unavailable)
        }
        /// The instance profiles. Deliberately not recorded, as `instances`:
        /// a listing read is no action.
        fn instance_profiles(&self) -> Result<Vec<InstanceProfileInfo>, ClientError> {
            Ok(self.profiles.lock().unwrap().clone())
        }
        fn instance_profile(&self, profile: &str) -> Result<InstanceProfileInfo, ClientError> {
            self.profiles
                .lock()
                .unwrap()
                .iter()
                .find(|p| p.id == profile)
                .cloned()
                .ok_or_else(|| ClientError::NoInstanceProfile(profile.to_string()))
        }
        /// The manager writes the pool section and refuses a name the pool
        /// already has; the fake keeps both rules, so an import that needs a
        /// profile of its own has to create it here as it has to there.
        fn create_instance_profile(
            &self,
            profile: &str,
            server_profile: &str,
        ) -> Result<(), ClientError> {
            self.record("create_instance_profile", profile);
            if self
                .profiles
                .lock()
                .unwrap()
                .iter()
                .any(|p| p.id == profile)
            {
                return Err(ClientError::InstanceProfileExists(profile.to_string()));
            }
            self.profiles.lock().unwrap().push(InstanceProfileInfo {
                id: profile.to_string(),
                server_profile: server_profile.to_string(),
                entries: vec![],
                revision: String::new(),
            });
            Ok(())
        }
        /// The rows `with_names` set. Deliberately not recorded: a listing
        /// read is no action.
        fn profile_names(&self) -> Result<Vec<ProfileName>, ClientError> {
            Ok(self.names.lock().unwrap().clone())
        }
        /// S7m2: the rows `with_servers` set, as the manager answers them.
        fn server_profiles(&self) -> Result<Vec<pai_core::client::ServerProfileInfo>, ClientError> {
            Ok(self.servers.lock().unwrap().clone())
        }
        /// V4a: the call is recorded with its arguments, and the manager draws
        /// the id `drawn-profile`.
        fn create_instance_profile_named(
            &self,
            name: &str,
            server_profile: &str,
            from: &str,
        ) -> Result<String, ClientError> {
            self.log.lock().unwrap().push(format!(
                "create_instance_profile_named name={name} server={server_profile} from={from}"
            ));
            // The manager writes the pool section under the drawn id, so a
            // later verb on that id finds the profile, as it does there.
            self.profiles.lock().unwrap().push(InstanceProfileInfo {
                id: "drawn-profile".to_string(),
                server_profile: server_profile.to_string(),
                entries: vec![],
                revision: String::new(),
            });
            self.names.lock().unwrap().push(ProfileName {
                kind: "instance".to_string(),
                id: "drawn-profile".to_string(),
                name: name.to_string(),
            });
            Ok("drawn-profile".to_string())
        }
        fn create_model_profile(
            &self,
            profile: &str,
            source: &ModelProfileSource,
        ) -> Result<(), ClientError> {
            self.record("create_model_profile", profile);
            if let Some(e) = &self.fail_create_model {
                return Err(e.clone());
            }
            let (from, values) = source.as_source();
            self.created
                .lock()
                .unwrap()
                .push((profile.to_string(), from, values.clone()));
            // The manager appends the new profile's section to `models.ini`, and
            // `add_instance_profile_model` refuses a model that pool has no
            // section for: the fake keeps its pool in step with its creates, so
            // an entry of a profile the same fake created goes through here as
            // it does with the manager. The section's text is the header and the
            // call's keys: only the section's name is read.
            let mut files = self.files.lock().unwrap();
            let pool = files.entry("models.ini".to_string()).or_default();
            if !pool.is_empty() && !pool.ends_with('\n') {
                pool.push('\n');
            }
            pool.push_str(&format!("[{profile}]\n"));
            for (key, value) in &values {
                pool.push_str(&format!("{key} = {value}\n"));
            }
            drop(files);
            Ok(())
        }
        fn create_model_profile_named(
            &self,
            name: &str,
            from: &str,
            values: &[(String, String)],
        ) -> Result<String, ClientError> {
            self.record("create_model_profile_named", name);
            if let Some(e) = &self.fail_create_model {
                return Err(e.clone());
            }
            let mut files = self.files.lock().unwrap();
            let pool = files.entry("models.ini".to_string()).or_default();
            if !pool.is_empty() && !pool.ends_with('\n') {
                pool.push('\n');
            }
            pool.push_str("[drawn-model]\n");
            for (key, value) in values {
                pool.push_str(&format!("{key} = {value}\n"));
            }
            drop(files);
            self.created.lock().unwrap().push((
                "drawn-model".to_string(),
                from.to_string(),
                values.to_vec(),
            ));
            Ok("drawn-model".to_string())
        }
        fn copy_instance_profile_carrying(
            &self,
            from: &str,
            profile: &str,
            carry: &[&str],
        ) -> Result<(), ClientError> {
            self.record(
                "copy_instance_profile_carrying",
                &format!("{from} {profile} {}", carry.join(" ")),
            );
            Ok(())
        }
        fn create_instance_profile_named_carrying(
            &self,
            name: &str,
            server_profile: &str,
            from: &str,
            carry: &[&str],
        ) -> Result<String, ClientError> {
            self.record(
                "create_instance_profile_named_carrying",
                &format!("{name} {server_profile} {from} {}", carry.join(" ")),
            );
            Ok("drawn-profile".to_string())
        }
        /// The trait's Shadow add (STEP 31): the name it is given is recorded
        /// (`shadow_named`), and the add or the copy draws the Shadow's id.
        fn add_instance_profile_shadow(
            &self,
            profile: &str,
            original: &str,
            name: &str,
            from_profile: &str,
            from_entry: &str,
        ) -> Result<(String, Affected), ClientError> {
            self.shadow_names.lock().unwrap().push((
                profile.to_string(),
                original.to_string(),
                name.to_string(),
            ));
            if from_profile.is_empty() {
                self.add_model_listed(profile, original, name)
            } else {
                self.add_model_copy(profile, original, name, from_profile, from_entry)
            }
        }
        fn set_instance_profile_model(
            &self,
            profile: &str,
            model: &str,
            values: &[(String, String)],
            _revision: &str,
        ) -> Result<Affected, ClientError> {
            self.record("set_instance_profile_model", &format!("{profile} {model}"));
            if let Some(e) = &self.fail_set_entry {
                return Err(e.clone());
            }
            // The manager's save, in its order: no pool section of that name is
            // `NoInstanceProfile`, and an entry the profile does not list is the
            // keyed `no-instance-profile-model`, so keys saved into an entry
            // nobody added fail here as they do with the manager.
            let mut profiles = self.profiles.lock().unwrap();
            let Some(p) = profiles.iter_mut().find(|p| p.id == profile) else {
                return Err(ClientError::NoInstanceProfile(profile.to_string()));
            };
            if !p.entries.iter().any(|entry| entry == model) {
                return Err(ClientError::Invalid(pai_core::checks::Refusal {
                    key: "no-instance-profile-model",
                    values: [profile.to_string(), model.to_string()].to_vec(),
                }));
            }
            // The pool text the entry read comes from: the entry's section now
            // holds exactly `values` (`GetInstanceProfile`'s text, the revision).
            p.revision =
                pai_core::instance_profiles::set_entry_keys(&p.revision, profile, model, values);
            drop(profiles);
            self.entries_set.lock().unwrap().push((
                profile.to_string(),
                model.to_string(),
                values.to_vec(),
            ));
            Ok(Affected::default())
        }
    }

    /// Whether another Shadow of the profile `p` holds the name `name`, letter
    /// case ignored (the manager's name rule, STEP 31).
    fn name_taken(p: &InstanceProfileInfo, name: &str) -> bool {
        pai_core::instance_profiles::parse(&p.revision)
            .into_iter()
            .flat_map(|q| q.entries)
            .any(|e| e.name.is_some_and(|held| held.eq_ignore_ascii_case(name)))
    }

    /// The manager's `profile-name-taken` refusal for `name`.
    fn profile_name_taken(name: &str) -> ClientError {
        ClientError::Invalid(pai_core::checks::Refusal {
            key: "profile-name-taken",
            values: vec![name.to_string()],
        })
    }

    /// Puts the Shadow `drawn` of `model` into the profile `p` as the manager
    /// writes it: the entry keyed by its drawn id, `same-as` the model, the
    /// keys after it, in the pool text the profile answers as its revision (a
    /// profile with no text yet gets its header first).
    fn put_shadow(
        p: &mut InstanceProfileInfo,
        drawn: &str,
        model: &str,
        keys: &[(String, String)],
    ) {
        // The pool text the profile was given with, when it holds the profile's
        // section; a fixture's revision that does not is replaced by the section.
        let holds = pai_core::instance_profiles::parse(&p.revision)
            .iter()
            .any(|q| q.id == p.id);
        let base = if holds {
            p.revision.clone()
        } else {
            format!("[{}]\nServerProfile = {}\n\n", p.id, p.server_profile)
        };
        let text = pai_core::instance_profiles::add_entry(&base, &p.id, drawn);
        let text = pai_core::ini::text::set_key(
            &text,
            &format!("{}/{drawn}", p.id),
            pai_core::instance_profiles::SAME_AS,
            model,
        );
        // `set_entry_keys` drops the reserved name lines it is given, so the
        // Shadow's `display-name` is written beside the hardware keys, and so
        // is `enabled`, which it drops too.
        let reserved = |key: &str| {
            pai_core::profile_ids::is_name_key(key) || key.eq_ignore_ascii_case("enabled")
        };
        let hardware: Vec<(String, String)> = keys
            .iter()
            .filter(|(key, _)| !reserved(key))
            .cloned()
            .collect();
        let mut revision =
            pai_core::instance_profiles::set_entry_keys(&text, &p.id, drawn, &hardware);
        for (key, value) in keys.iter().filter(|(key, _)| reserved(key)) {
            revision =
                pai_core::ini::text::set_key(&revision, &format!("{}/{drawn}", p.id), key, value);
        }
        p.revision = revision;
        p.entries.push(drawn.to_string());
    }

    /// Whether the manager serves a file of this name for reading: a copy of
    /// `config_file`, `read_only_file` and `strata_file`
    /// (`pai-manager`, `manager/service.rs`). A name added there and not here
    /// fails the test that reads it; a name dropped there must be dropped here.
    /// All but the retired assignment record: no client may ask for it, so the
    /// fake refuses it.
    fn manager_serves(name: &str) -> bool {
        let server = |n: &str| {
            n.strip_prefix("server@")
                .and_then(|n| n.strip_suffix(".ini"))
                .is_some_and(pai_core::paths::valid_instance_id)
        };
        match name.strip_prefix("strata/") {
            Some(n) => matches!(n, "models.ini" | "instances.ini" | "model-tags.ini") || server(n),
            None => {
                matches!(
                    name,
                    "models.ini"
                        | "models.ini.disabled"
                        | RECORD_FILE
                        | "instances.ini"
                        | "model-tags.ini"
                ) || server(name)
            }
        }
    }

    /// The manager a test binary's `backend()` has by default: no instance to
    /// run (every action and probe is `Unavailable`, as with no manager, so no
    /// test spawns or kills a llama-server), and the configuration files kept
    /// where `Direct` keeps them, the per-user files under the test redirect,
    /// so the e2e phases that read them back keep working. Where the manager's
    /// bytes go is pinned with `FakeClient`, not with this.
    pub struct DiskClient;

    impl DiskClient {
        fn path(name: &str) -> Result<std::path::PathBuf, ClientError> {
            match name {
                "server@default.ini" => Ok(crate::paths::server_ini()),
                "models.ini" => Ok(crate::paths::models_ini()),
                "models.ini.disabled" => Ok(crate::paths::models_disabled_ini()),
                // A missing record reads as none, as the manager answers it.
                RECORD_FILE => Ok(crate::paths::model_profiles_ini()),
                _ => Err(ClientError::BadFileName),
            }
        }
    }

    impl FakeClient {
        /// The plain add: the name another Shadow of the profile holds is the
        /// manager's `profile-name-taken`, nothing written; a repeat of the model
        /// is allowed (STEP 31: a model may be added any number of times).
        fn add_model_listed(
            &self,
            profile: &str,
            model: &str,
            name: &str,
        ) -> Result<(String, Affected), ClientError> {
            self.record("add_instance_profile_model", &format!("{profile} {model}"));
            if let Some(e) = &self.fail_add_model {
                return Err(e.clone());
            }
            let holds = self
                .files
                .lock()
                .unwrap()
                .get("models.ini")
                .map(|text| {
                    pai_core::ini::parse_sections(text)
                        .iter()
                        .any(|section| section.id == model)
                })
                .unwrap_or(false);
            if !holds {
                return Err(ClientError::Invalid(pai_core::checks::Refusal {
                    key: "no-model-profile-named",
                    values: vec![model.to_string()],
                }));
            }
            let mut profiles = self.profiles.lock().unwrap();
            let Some(p) = profiles.iter_mut().find(|p| p.id == profile) else {
                return Err(ClientError::NoInstanceProfile(profile.to_string()));
            };
            if name_taken(p, name) {
                return Err(profile_name_taken(name));
            }
            // The manager draws the Shadow's id and keys the entry by it, with
            // `same-as` the model and `display-name` the name (STEP 31).
            let drawn = format!("{:08x}", 0x5a5a_0000u32 + p.entries.len() as u32);
            put_shadow(
                p,
                &drawn,
                model,
                &[("display-name".to_string(), name.to_string())],
            );
            drop(profiles);
            Ok((drawn, Affected::default()))
        }
        /// The copy: a fresh Shadow of the model, named `name`, as the manager
        /// draws it (the copied hardware is not modelled here).
        fn add_model_copy(
            &self,
            profile: &str,
            model: &str,
            name: &str,
            from_profile: &str,
            from_model: &str,
        ) -> Result<(String, Affected), ClientError> {
            self.record(
                "add_instance_profile_model_from",
                &format!("{profile} {model} {from_profile} {from_model}"),
            );
            let mut profiles = self.profiles.lock().unwrap();
            let Some(p) = profiles.iter_mut().find(|p| p.id == profile) else {
                return Err(ClientError::NoInstanceProfile(profile.to_string()));
            };
            if name_taken(p, name) {
                return Err(profile_name_taken(name));
            }
            let drawn = format!("{:08x}", 0x5b5b_0000u32 + p.entries.len() as u32);
            put_shadow(
                p,
                &drawn,
                model,
                &[("display-name".to_string(), name.to_string())],
            );
            drop(profiles);
            Ok((drawn, Affected::default()))
        }
    }

    impl ManagerClient for DiskClient {
        /// F3a: no folder named, so the per-user rule applies as before.
        fn models_dir(&self) -> Result<String, ClientError> {
            Ok(String::new())
        }
        fn list_instances(&self) -> Result<Vec<String>, ClientError> {
            Err(ClientError::Unavailable)
        }
        /// The record the packages ship, as the manager of these files reads
        /// it: the instance `default` running the server profile `default`, so
        /// the server file keeps the name `path` maps.
        fn instances(&self) -> Result<Vec<InstanceInfo>, ClientError> {
            Ok(vec![InstanceInfo {
                urls: Vec::new(),
                bind: String::new(),
                dynamic_port: false,
                id: super::INSTANCE.to_string(),
                engine: "llama.cpp".to_string(),
                server_profile: Some(super::INSTANCE.to_string()),
                port: 0,
                profile_tags: Vec::new(),
                instance_tags: Vec::new(),
                label: None,
                converged: true,
                reason: None,
                pending_restart: false,
                instance_profile: None,
                hostname: None,
                display: String::new(),
                ..Default::default()
            }])
        }
        fn status(&self, _id: &str) -> Result<InstanceState, ClientError> {
            Err(ClientError::Unavailable)
        }
        fn start(&self, _id: &str) -> Result<(), ClientError> {
            Err(ClientError::Unavailable)
        }
        fn stop(&self, _id: &str) -> Result<(), ClientError> {
            Err(ClientError::Unavailable)
        }
        fn restart(&self, _id: &str) -> Result<(), ClientError> {
            Err(ClientError::Unavailable)
        }
        fn read_file(&self, name: &str) -> Result<Option<ManagerFile>, ClientError> {
            match std::fs::read_to_string(Self::path(name)?) {
                Ok(text) => Ok(Some(ManagerFile {
                    text,
                    withheld: false,
                })),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(ClientError::Io(format!("{:?}", e.kind()))),
            }
        }
        fn write_file(
            &self,
            name: &str,
            contents: &str,
            _keep_api_key: bool,
        ) -> Result<(), ClientError> {
            let path = Self::path(name)?;
            let io = |e: std::io::Error| ClientError::Io(format!("{:?}", e.kind()));
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(io)?;
            }
            crate::ini::atomic_write(&path, contents).map_err(io)
        }
        fn delete_model_profile(&self, profile: &str) -> Result<Affected, ClientError> {
            // V4b: the section goes out of the one pool file, as the manager removes it.
            let path = Self::path("models.ini")?;
            let io = |e: std::io::Error| ClientError::Io(format!("{:?}", e.kind()));
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(io(e)),
            };
            if let Some(rest) = crate::ini::text::delete_section(&text, profile) {
                crate::ini::atomic_write(&path, &rest).map_err(io)?;
            }
            Ok(Affected::default())
        }
        fn boot_enabled(&self, _id: &str) -> Result<bool, ClientError> {
            Err(ClientError::Unavailable)
        }
        fn set_boot_enabled(&self, _id: &str, _enabled: bool) -> Result<(), ClientError> {
            Err(ClientError::Unavailable)
        }
        fn authenticate(&self, _user: &str, _password: &str) -> Result<(bool, bool), ClientError> {
            Err(ClientError::Unavailable)
        }
    }

    /// `backend()` in a test binary when no `scoped` is active on the thread.
    pub fn default_backend() -> &'static super::Backend {
        static DEFAULT: std::sync::OnceLock<super::Backend> = std::sync::OnceLock::new();
        DEFAULT.get_or_init(|| {
            super::Backend::Manager(super::ManagerBackend::new(Box::new(|| {
                Ok(Box::new(DiskClient) as super::Client)
            })))
        })
    }

    thread_local! {
        static SCOPED: std::cell::Cell<Option<&'static super::Backend>> =
            const { std::cell::Cell::new(None) };
    }

    /// What `backend()` returns on this thread.
    pub fn current() -> &'static super::Backend {
        SCOPED.with(|s| s.get()).unwrap_or_else(default_backend)
    }

    /// Run `f` with `backend()` returning `b` on this thread (not on threads
    /// `f` spawns), then put back what it returned before, even on a panic.
    pub fn scoped<R>(b: super::Backend, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<&'static super::Backend>);
        impl Drop for Restore {
            fn drop(&mut self) {
                SCOPED.with(|s| s.set(self.0));
            }
        }
        let b: &'static super::Backend = Box::leak(Box::new(b));
        let _restore = Restore(SCOPED.with(|s| s.replace(Some(b))));
        f()
    }

    /// A llama-server stand-in on a free loopback port: records each request
    /// as `"<METHOD> <path>"` in `log` and answers the snapshot calls
    /// (`/models` with no model loaded, `/health`, a slot restore). Its thread
    /// lives as long as the test binary.
    pub fn http_stub(log: &Log) -> u16 {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let log = log.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let head_end = loop {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break None,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                    if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(i + 4);
                    }
                };
                let Some(head_end) = head_end else { continue };
                let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
                let length: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("Content-Length: "))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                while raw.len() < head_end + length {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => raw.extend_from_slice(&buf[..n]),
                    }
                }
                let line = head.lines().next().unwrap_or("");
                let mut parts = line.split(' ');
                let request = format!(
                    "{} {}",
                    parts.next().unwrap_or(""),
                    parts.next().unwrap_or("")
                );
                log.lock().unwrap().push(request.clone());
                let body = if request.starts_with("GET /models") {
                    r#"{"data":[]}"#
                } else if request.starts_with("GET /health") {
                    r#"{"status":"ok"}"#
                } else {
                    r#"{"id_slot":0,"n_restored":1,"n_read":1}"#
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        port
    }

    /// A `Manager` backend over `client`.
    pub fn backend(client: FakeClient) -> super::Backend {
        let client = std::sync::Mutex::new(Some(client));
        super::Backend::Manager(super::ManagerBackend::new(Box::new(move || {
            let c = client.lock().unwrap().take().expect("connected twice");
            Ok(Box::new(c) as super::Client)
        })))
    }
}

/// E2E phase (an isolated test of `tests/mod.rs`): the save of
/// a server config read with the API key withheld. `server_cfg::load` reads
/// no key (the manager blanked it); saved untouched, the manager is asked to
/// keep its own; saved with a key the user typed, that key is sent and
/// nothing kept.
#[cfg(test)]
pub(crate) fn api_key_kept_e2e() {
    use crate::server_cfg::{self, ServerConfig};
    use fake::FakeClient;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_file(
            "server@default.ini",
            "[Server]\nPort = 8099\nOpencodeApiKey =\n",
        )
        .with_file(
            "models.ini",
            "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
        );
    *c.withhold.lock().unwrap() = true;
    let files = c.files.clone();
    let file = || {
        files
            .lock()
            .unwrap()
            .get("server@default.ini")
            .cloned()
            .unwrap_or_default()
    };
    fake::scoped(fake::backend(c), || {
        let cfg = server_cfg::load().expect("the read answers");
        assert_eq!(cfg.port, Some(8099));
        assert_eq!(cfg.opencode_api_key, None, "the manager blanked it");
        assert!(backend().api_key_withheld(), "load read it withheld");

        // Untouched (another field changed): the manager keeps its key.
        log.lock().unwrap().clear();
        server_cfg::save(&ServerConfig {
            port: Some(8100),
            ..cfg.clone()
        })
        .expect("server save");
        assert_eq!(
            fake::writes(&log),
            [format!(
                "write_file server@default.ini {}",
                fake::KEEP_API_KEY
            )]
        );
        assert_eq!(server_cfg::from_text(&file()).port, Some(8100));

        // A key typed in: sent as typed, nothing kept.
        log.lock().unwrap().clear();
        server_cfg::save(&ServerConfig {
            opencode_api_key: Some("sk-typed-0000".into()),
            ..cfg.clone()
        })
        .expect("server save with a key");
        assert_eq!(fake::writes(&log), ["write_file server@default.ini"]);
        assert_eq!(
            server_cfg::from_text(&file()).opencode_api_key,
            Some("sk-typed-0000".into())
        );
    });
}

/// E2E phase (an isolated test of `tests/mod.rs`): the
/// `Manager` backend's start and restart, which load server.ini, and that it
/// leaves the per-user tree to the manager (no model profiles or binary check, no log
/// rotation).
#[cfg(test)]
pub(crate) fn server_control_e2e() {
    use fake::FakeClient;
    use pai_core::client::InstanceState;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());

    // The Windows manager: the log is the service's file in the machine-wide
    // log directory, the config files the machine-wide ones, as on Linux.
    let log_file = crate::paths::instance_log(INSTANCE).expect("valid id");
    assert_eq!(
        log_file.parent(),
        Some(crate::paths::system_log_dir().as_path())
    );
    assert_eq!(
        log_source_for(Kind::Manager, Os::Windows),
        LogSource::File(log_file)
    );
    let windows = os_backend_for(Os::Windows);
    for file in ConfigFile::ALL {
        assert_eq!(
            windows.config_path(file),
            crate::paths::engine_config_dir().join(file.manager_name()),
            "{file:?}"
        );
    }

    // Under the redirect the Linux backend never dials the system bus: a
    // socket of ours stands in for it, and nothing may connect to it. The only
    // place in this binary that sets `DBUS_SYSTEM_BUS_ADDRESS`.
    #[cfg(target_os = "linux")]
    {
        let socket = dir.path().join("system-bus");
        let listener = std::os::unix::net::UnixListener::bind(&socket).expect("bind bus socket");
        listener.set_nonblocking(true).expect("nonblocking");
        std::env::set_var(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}", socket.display()),
        );
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let connected = system_connect().map(|_| ());
            // The backend this OS builds, over the real connect.
            let running =
                Backend::Manager(ManagerBackend::new(Box::new(system_connect))).is_running();
            let _ = tx.send((connected, running));
        });
        match rx.recv_timeout(std::time::Duration::from_secs(10)) {
            Ok((connected, running)) => {
                assert_eq!(connected, Err(ClientError::Unavailable), "system_connect");
                assert!(!running, "the manager backend reads as not running");
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                panic!("system_connect or backend() did not return within 10 s")
            }
            Err(e) => panic!("the probe thread panicked: {e:?}"),
        }
        match listener.accept() {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Ok(_) => panic!("something dialed the system bus under the test redirect"),
            Err(e) => panic!("accept: {e}"),
        }
    }

    // The per-user server.ini is not the instance's config under this
    // backend: the manager's server@default.ini is (8099 below).
    let server_ini = crate::paths::server_ini();
    std::fs::create_dir_all(server_ini.parent().unwrap()).expect("config dir");
    std::fs::write(&server_ini, "[Server]\nPort = 9999\n").expect("server.ini");
    const MANAGED: &str = "[Server]\nPort = 8099\n";
    // No models.ini and no llama-server binary: those are the manager's to
    // check under this backend, not the configurator's.
    assert!(!crate::paths::models_ini().exists());

    // Started from Inactive: one start of default, the config read back from
    // the manager.
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Inactive).with_file("server@default.ini", MANAGED),
    );
    match b.start() {
        Ok(Some(cfg)) => assert_eq!(cfg.port_or_default(), 8099),
        other => panic!("start from Inactive: {other:?}"),
    }
    assert_eq!(fake::actions(&log), ["start default"]);

    // Already there (Activating is a start under way): nothing asked.
    for state in [InstanceState::Active, InstanceState::Activating] {
        let log = fake::log();
        let b = fake::backend(FakeClient::new(&log, state.clone()));
        assert!(matches!(b.start(), Ok(None)), "{state:?}");
        assert!(fake::actions(&log).is_empty(), "{state:?}: {log:?}");
    }

    // A refused start and no manager: the client's text.
    for e in [ClientError::NotAuthorized, ClientError::Unavailable] {
        let log = fake::log();
        let mut c = FakeClient::new(&log, InstanceState::Inactive);
        c.fail_actions = Some(e.clone());
        if e == ClientError::Unavailable {
            c.fail_status = Some(e.clone());
        }
        let b = fake::backend(c);
        match b.start() {
            Err(text) => assert_eq!(text, e.text(), "{e:?}"),
            Ok(x) => panic!("{e:?}: started {x:?}"),
        }
        match b.restart() {
            Err(text) => assert_eq!(text, e.text(), "{e:?}"),
            Ok(x) => panic!("{e:?}: restarted {x:?}"),
        }
    }

    // Restart: the manager's restart, the config read back from the manager.
    let log = fake::log();
    let b = fake::backend(
        FakeClient::new(&log, InstanceState::Active).with_file("server@default.ini", MANAGED),
    );
    match b.restart() {
        Ok(Some(cfg)) => assert_eq!(cfg.port_or_default(), 8099),
        other => panic!("restart: {other:?}"),
    }
    assert_eq!(fake::actions(&log), ["restart default"]);

    // The per-user log is not this backend's: a log well past the rotation
    // threshold (settings default) is neither closed on start nor on stop.
    let server_log = crate::paths::server_log();
    let logs = server_log.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&logs).expect("logs dir");
    let big = "x".repeat(2 * 1024 * 1024);
    std::fs::write(&server_log, &big).expect("big log");
    let log = fake::log();
    let b = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    assert!(matches!(b.start(), Ok(Some(_))));
    assert_eq!(b.stop(), Ok(true));
    assert_eq!(fake::actions(&log), ["start default", "stop default"]);
    assert_eq!(
        std::fs::read_to_string(&server_log).expect("log still there"),
        big,
        "log untouched"
    );
    let listed: Vec<_> = std::fs::read_dir(&logs)
        .expect("logs dir")
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(listed, [std::ffi::OsString::from("llama-server.log")]);
}

/// E2E phase (an isolated test of `tests/mod.rs`): every
/// reader and writer of the instance's configuration files goes through the
/// seam. `Direct` keeps the per-user files under their names; the `Manager`
/// backend reads and writes the manager's files and nothing under the
/// per-user config directory; a write the manager refuses reaches the caller
/// (the CLI, the GUI's save status) as the refusal's own text.
#[cfg(test)]
pub(crate) fn config_seam_e2e() {
    use crate::model_profiles::{self, ModelProfile};
    use crate::paths;
    use crate::server_cfg::{self, ServerConfig};
    use fake::FakeClient;
    use pai_core::client::InstanceState;
    let dir = tempfile::tempdir().expect("tempdir");
    paths::redirect_for_tests(dir.path());
    let user = paths::config_dir();

    // ── Direct: the per-user files, under the names they always had ──────
    let d = Backend::Direct;
    for (file, path) in [
        (ConfigFile::Server, paths::server_ini()),
        (ConfigFile::Models, paths::models_ini()),
        (ConfigFile::ModelsDisabled, paths::models_disabled_ini()),
    ] {
        assert_eq!(d.config_path(file), path, "{file:?}");
        assert_eq!(d.read_config(file), Ok(None), "{file:?}: no file yet");
        let text = format!("; {file:?}\r\n[m]\r\nctx-size = 4096\r\n");
        assert_eq!(d.write_config(file, &text), Ok(()), "{file:?}");
        assert_eq!(std::fs::read_to_string(&path).expect("written"), text);
        assert_eq!(d.read_config(file), Ok(Some(text)), "{file:?}");
    }

    // A write that fails: an error, the old file kept, no temp file left.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let listing = || {
            let mut v: Vec<_> = std::fs::read_dir(&user)
                .expect("config dir")
                .map(|e| e.unwrap().file_name())
                .collect();
            v.sort();
            v
        };
        let before = listing();
        let old = std::fs::read_to_string(paths::server_ini()).expect("server.ini");
        std::fs::set_permissions(&user, std::fs::Permissions::from_mode(0o555)).expect("chmod");
        // Root ignores the mode: only check what a failing write does when
        // a write really fails.
        let probe = std::fs::write(user.join("probe"), "x");
        let result = probe
            .is_err()
            .then(|| d.write_config(ConfigFile::Server, "[Server]\nPort = 1\n"));
        std::fs::set_permissions(&user, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        if let Some(result) = result {
            assert!(result.is_err(), "a failed write is an error: {result:?}");
            assert_eq!(
                std::fs::read_to_string(paths::server_ini()).expect("server.ini"),
                old
            );
            assert_eq!(listing(), before, "no temp file left");
        } else {
            let _ = std::fs::remove_file(user.join("probe"));
        }
    }

    // A file that cannot be read is an error, not "no file": a directory
    // in its place.
    std::fs::remove_file(paths::models_disabled_ini()).expect("remove");
    std::fs::create_dir(paths::models_disabled_ini()).expect("dir in its place");
    assert!(
        d.read_config(ConfigFile::ModelsDisabled).is_err(),
        "an unreadable file is not none"
    );
    std::fs::remove_dir(paths::models_disabled_ini()).expect("remove dir");

    // ── Manager: the manager's files, shown where the manager keeps them ──
    let log = fake::log();
    let m = fake::backend(FakeClient::new(&log, InstanceState::Inactive));
    for file in ConfigFile::ALL {
        assert_eq!(
            m.config_path(file),
            paths::engine_config_dir().join(file.manager_name()),
            "{file:?}"
        );
    }
    // The engine's directory, not the framework's (bff.ini's).
    assert_ne!(
        m.config_path(ConfigFile::Models).parent(),
        Some(paths::system_config_dir().as_path()),
        "the instance files are the engine's"
    );

    // Reads: from the manager, never from the per-user files, which say
    // something else here.
    std::fs::write(paths::server_ini(), "[Server]\nPort = 9999\n").expect("user server.ini");
    std::fs::write(
        paths::models_ini(),
        "[user-only]\nmodel = /models/user-only.gguf\n",
    )
    .expect("user models.ini");
    let seeded = || {
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file("server@default.ini", "[Server]\nPort = 8099\n")
            .with_file(
                "models.ini",
                "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
            )
            .with_file(
                "models.ini.disabled",
                "[Qwen3.8-Flash-Next]\nmodel = /models/Qwen3.8-Flash-Next-IQ3_S.gguf\n",
            )
    };
    fake::scoped(fake::backend(seeded()), || {
        assert_eq!(
            server_cfg::load()
                .expect("the read answers")
                .port_or_default(),
            8099,
            "server.ini"
        );
        let enabled: Vec<String> = model_profiles::load_all()
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(enabled, ["Qwen3.8-27B"], "models.ini");
        let listed: Vec<(String, bool)> = model_profiles::load_listed()
            .into_iter()
            .map(|l| (l.model_profile.id, l.enabled))
            .collect();
        assert_eq!(
            listed,
            [
                ("Qwen3.8-27B".to_string(), true),
                ("Qwen3.8-Flash-Next".to_string(), false)
            ]
        );
    });

    // Writes: the manager's files, and nothing under the per-user directory.
    std::fs::remove_dir_all(&user).expect("clear the per-user config");
    let nothing_per_user = |when: &str| {
        for name in ["server.ini", "models.ini", "models.ini.disabled"] {
            assert!(
                !user.join(name).exists(),
                "{when}: {name} written under the per-user config directory"
            );
        }
    };
    let c = seeded();
    let files = c.files.clone();
    let file = |name: &str| files.lock().unwrap().get(name).cloned().unwrap_or_default();
    let ids = |text: String| -> Vec<String> {
        crate::ini::parse_sections(&text)
            .into_iter()
            .map(|s| s.id)
            .collect()
    };
    let cfg = ServerConfig {
        port: Some(8100),
        models_dir: Some(dir.path().join("models").display().to_string()),
        state_dir: Some(dir.path().join("state").display().to_string()),
        ..Default::default()
    };
    let q8 = ModelProfile::new_default(
        "Qwen3.8-27B-Q8".into(),
        "/models/Qwen3.8-27B-Q8_0.gguf".into(),
    );
    fake::scoped(fake::backend(c), || {
        log.lock().unwrap().clear();
        server_cfg::save(&cfg).expect("server save");
        assert_eq!(fake::writes(&log), ["write_file server@default.ini"]);
        assert_eq!(
            file("server@default.ini"),
            pai_core::server_cfg::render_for(&cfg, dirs_left_unset(Kind::Manager, Os::current()))
        );
        nothing_per_user("server_cfg::save");

        log.lock().unwrap().clear();
        model_profiles::save(&q8).expect("preset save");
        assert_eq!(fake::writes(&log), ["write_file models.ini"]);
        assert_eq!(ids(file("models.ini")), ["Qwen3.8-27B", "Qwen3.8-27B-Q8"]);
        let section = crate::ini::parse_sections(&file("models.ini"))
            .into_iter()
            .find(|s| s.id == "Qwen3.8-27B-Q8")
            .expect("saved section");
        assert_eq!(
            section.keys.get("model").map(String::as_str),
            Some("/models/Qwen3.8-27B-Q8_0.gguf")
        );
        nothing_per_user("model_profiles::save");

        // Switched off: the destination written first, as with the files.
        log.lock().unwrap().clear();
        model_profiles::set_enabled("Qwen3.8-27B", false).expect("switch off");
        assert_eq!(
            fake::writes(&log),
            ["write_file models.ini.disabled", "write_file models.ini"]
        );
        assert_eq!(ids(file("models.ini")), ["Qwen3.8-27B-Q8"]);
        assert_eq!(
            ids(file("models.ini.disabled")),
            ["Qwen3.8-Flash-Next", "Qwen3.8-27B"]
        );
        log.lock().unwrap().clear();
        model_profiles::set_enabled("Qwen3.8-27B", true).expect("switch on");
        assert_eq!(
            fake::writes(&log),
            ["write_file models.ini", "write_file models.ini.disabled"]
        );
        assert_eq!(ids(file("models.ini.disabled")), ["Qwen3.8-Flash-Next"]);
        assert_eq!(ids(file("models.ini")), ["Qwen3.8-27B-Q8", "Qwen3.8-27B"]);

        model_profiles::rename("Qwen3.8-27B-Q8", "Qwen3.8-27B-Q8_0").expect("rename");
        assert_eq!(ids(file("models.ini")), ["Qwen3.8-27B-Q8_0", "Qwen3.8-27B"]);
        model_profiles::delete("Qwen3.8-Flash-Next").expect("delete");
        assert!(ids(file("models.ini.disabled")).is_empty());
        nothing_per_user("set_enabled, rename, delete");

        // Under the manager on Linux and Windows nothing seeds ModelsDir into
        // its server file: an unset one is the instance's default folder
        // (`paths::instance_models_dir`), and a folder inferred from a model
        // path or a download could be one the instance's account cannot
        // read. macOS seeds it as before.
        let seeds = !cfg!(any(windows, target_os = "linux"));
        let seeded_dir = |dir: &std::path::Path| seeds.then(|| dir.display().to_string());

        // A server save with both folders unset leaves them unset in the
        // manager's file: no line names either, nothing of the saving user's
        // home reaches it, and the user's default folder is not created.
        let user_models = std::path::PathBuf::from(crate::server_cfg::default_models_dir());
        assert!(
            user_models.starts_with(dir.path()),
            "fixture sanity: redirected"
        );
        let _ = std::fs::remove_dir(&user_models);
        let unset_dirs = ServerConfig {
            port: Some(8101),
            ..Default::default()
        };
        log.lock().unwrap().clear();
        server_cfg::save(&unset_dirs).expect("server save with the folders unset");
        assert_eq!(fake::writes(&log), ["write_file server@default.ini"]);
        let written = file("server@default.ini");
        let named = |key: &str| written.lines().any(|l| l.trim_start().starts_with(key));
        if seeds {
            assert!(named("ModelsDir") && named("StateDir"), "{written}");
        } else {
            assert!(!named("ModelsDir") && !named("StateDir"), "{written}");
            assert!(
                !written.contains(&*user_models.to_string_lossy())
                    && !written.contains(&*dir.path().to_string_lossy()),
                "a folder of the saving user's in the manager's file:\n{written}"
            );
            assert!(
                !user_models.exists(),
                "the user's default models folder created for nothing"
            );
        }
        assert_eq!(server_cfg::from_text(&written).port, Some(8101));

        // The first model profile saved with no ModelsDir seeds it in the server
        // file only where the folders are not left unset (above).
        files.lock().unwrap().insert(
            "server@default.ini".into(),
            "[Server]\nPort = 8099\n".into(),
        );
        let llm = dir.path().join("llm");
        let model = llm.join("models").join("Qwen3.8-4B-Q4_K_M.gguf");
        model_profiles::save(&ModelProfile::new_default(
            "Qwen3.8-4B".into(),
            model.display().to_string(),
        ))
        .expect("preset save with ModelsDir unset");
        assert_eq!(
            server_cfg::from_text(&file("server@default.ini")).models_dir,
            seeded_dir(&llm)
        );

        // A download's model profile pins ModelsDir to where its files went, again
        // only where the folders are not left unset.
        files.lock().unwrap().insert(
            "server@default.ini".into(),
            "[Server]\nPort = 8099\n".into(),
        );
        let hf_root = dir.path().join("hf-models");
        let downloaded = ModelProfile::new_default(
            "Qwen3.8-8B".into(),
            hf_root
                .join("models")
                .join("example")
                .join("Qwen3.8-8B-GGUF")
                .join("Qwen3.8-8B-Q4_K_M.gguf")
                .display()
                .to_string(),
        );
        crate::hf::save_model_profile(&downloaded, &hf_root).expect("download's model profile");
        assert_eq!(
            server_cfg::from_text(&file("server@default.ini")).models_dir,
            seeded_dir(&hf_root)
        );
        assert!(ids(file("models.ini")).contains(&"Qwen3.8-8B".to_string()));
        nothing_per_user("ModelsDir seeding");
    });

    // ── Refused writes: the refusal's own text, and nothing changed ──────
    let refusal = pai_core::checks::Refusal {
        key: "not-whole-number-in-range",
        values: ["Port", "99999", "1", "65535"].map(String::from).to_vec(),
    };
    for e in [
        ClientError::Invalid(refusal),
        ClientError::NotAuthorized,
        ClientError::Unavailable,
    ] {
        let mut c = seeded();
        c.fail_write = Some(e.clone());
        let files = c.files.clone();
        let before = files.lock().unwrap().clone();
        fake::scoped(fake::backend(c), || {
            let err = server_cfg::save(&cfg).expect_err("server save refused");
            assert_eq!(err.to_string(), e.text(), "{e:?}: server_cfg::save");
            let err = model_profiles::save(&q8).expect_err("preset save refused");
            assert_eq!(err.to_string(), e.text(), "{e:?}: model_profiles::save");
            let err =
                model_profiles::set_enabled("Qwen3.8-27B", false).expect_err("switch refused");
            assert_eq!(err.to_string(), e.text(), "{e:?}: set_enabled");
        });
        assert_eq!(*files.lock().unwrap(), before, "{e:?}: nothing changed");
        nothing_per_user("a refused write");
    }

    // ── A read that fails stops the write ────────────────────────────────
    // Writing what an empty read leaves would replace the manager's file
    // with one section, or none: every other model profile lost.
    let e = ClientError::Io("PermissionDenied".into());
    let mut c = seeded();
    c.fail_read = Some(e.clone());
    let files = c.files.clone();
    let before = files.lock().unwrap().clone();
    log.lock().unwrap().clear();
    fake::scoped(fake::backend(c), || {
        for (what, result) in [
            ("model_profiles::save", model_profiles::save(&q8)),
            (
                "set_enabled off",
                model_profiles::set_enabled("Qwen3.8-27B", false),
            ),
            (
                "set_enabled on",
                model_profiles::set_enabled("Qwen3.8-Flash-Next", true),
            ),
            (
                "rename",
                model_profiles::rename("Qwen3.8-27B", "Qwen3.8-27B-Q8_0"),
            ),
            ("delete", model_profiles::delete("Qwen3.8-27B")),
            (
                "hf::save_model_profile",
                crate::hf::save_model_profile(&q8, &dir.path().join("hf-models")),
            ),
        ] {
            let err = result.expect_err(what);
            assert_eq!(err.to_string(), e.text(), "{what}");
        }
    });
    assert_eq!(fake::writes(&log), Vec::<String>::new(), "nothing written");
    assert_eq!(*files.lock().unwrap(), before, "the files as they were");
    nothing_per_user("a failed read");
}

#[cfg(test)]
#[path = "server_control_tests.rs"]
mod tests;

/// The server file of the instance is the profile `Instances()` names for it,
/// never `server@<id>.ini` (slice 13, ARCHITECTURE.md).
#[cfg(test)]
#[path = "instance_profile_tests.rs"]
mod instance_profile_tests;
