//! The manager's `GatewayConfig()` (ARCHITECTURE.md, "The gateway (R11", "Where
//! its configuration comes from"): the answer the gateway pulls each 5 s, built
//! per call from the key record and the instances. Answered to the gateway's own
//! account alone, judged before any file is read; no lock is held while a
//! hostname is resolved.

use super::api_keys::{read_records, record_path};
use super::service::{
    applied_digest_of, bind_interfaces, instance_cfg, pair_digest_in, read_applied, read_record,
    record_key, rekeying_refusal, serves_file, strata_inputs_now, AsRequester, Authority, Manager,
    ManagerError, Resolver, ServiceControl, UnitState,
};
use pai_core::api_keys::hash;
use pai_core::client::{
    bound_gateway_answer, gateway_config_json, gateway_config_of, GatewayBackend, GatewayConfig,
    GatewayKey, GatewayModel, GATEWAY_ANSWER_MAX_BYTES,
};
use pai_core::engine::Engine;
use pai_core::gateway_cfg::row_name;
use pai_core::profile_ids::is_name_key;
use pai_core::secrets::is_secret;
use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// The placeholder revision the bound is measured with: a hash's length, so the
/// hash put in its place keeps the answer's size.
const REVISION_PLACEHOLDER: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

/// What the configuration reads has logged, so a condition logs once when it begins.
#[derive(Debug, Default)]
pub(super) struct Notes {
    corrupt_record: bool,
    answer_bounded: bool,
    strata_record_unreadable: bool,
    /// One per engine's tag record, llama.cpp's first.
    model_tags_unreadable: [bool; 2],
}

/// The state a unit's service-manager state answers as in the design.
fn state_name(state: UnitState) -> &'static str {
    match state {
        UnitState::Active => "running",
        UnitState::Activating => "starting",
        UnitState::Deactivating => "stopping",
        UnitState::Inactive => "stopped",
        UnitState::Failed => "failed",
    }
}

/// A row's `group` and `startable` from the instance's record section: startable is a
/// marked, stopped instance with models that is not being re-keyed.
pub(super) fn switching(
    record: &str,
    id: &str,
    state: UnitState,
    models: &[GatewayModel],
) -> (Option<String>, bool) {
    let startable = record_key(record, id, "GatewayStart").as_deref() == Some("true")
        && matches!(state, UnitState::Inactive | UnitState::Failed)
        && !models.is_empty()
        && rekeying_refusal(record, id).is_none();
    (record_key(record, id, "ExclusiveGroup"), startable)
}

/// The loopback of `ip`'s family: what a wildcard listens on, as the row names it.
fn loopback(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
    }
}

/// The address the engine launched on `host` listens at: an IP literal as it is,
/// `localhost` the IPv4 loopback its launch passes for the name (`pai_core::launch`),
/// any other name through the resolver's first address.
fn host_ip(host: &str, resolver: &impl Resolver) -> Option<IpAddr> {
    if host.eq_ignore_ascii_case("localhost") {
        return Some(IpAddr::V4(Ipv4Addr::LOCALHOST));
    }
    match host.parse::<IpAddr>() {
        Ok(ip) => Some(ip),
        Err(_) => resolver.resolve(host).ok()?.first().copied(),
    }
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// `GatewayConfig()`: the key hashes and every instance's row, running or not.
    /// Refused with nothing read unless the caller is the gateway's account.
    pub fn gateway_config<W: AsRequester>(&self, who: &W) -> Result<GatewayConfig, ManagerError> {
        let who = who.as_requester();
        if who.principal.is_some() || !self.authority.is_gateway(&who.caller) {
            return Err(ManagerError::NotAuthorized);
        }
        let (keys, keyless) = self.gateway_keys()?;
        let mut backends = self.gateway_backends()?;
        self.join_model_tags(&mut backends);
        let cfg = GatewayConfig {
            revision: REVISION_PLACEHOLDER.to_string(),
            keys,
            options: serde_json::json!({}),
            backends,
            keyless,
        };
        let rows = cfg.backends.len();
        let mut answer = bound_gateway_answer(gateway_config_json(&cfg), GATEWAY_ANSWER_MAX_BYTES);
        self.note_bounded(answer["backends"].as_array().map_or(0, Vec::len) < rows);
        // The revision names the answer it is sent with (keys, options and rows).
        answer["revision"] = hash(&answer.to_string()).into();
        gateway_config_of(&answer).ok_or(ManagerError::Io(std::io::ErrorKind::InvalidData))
    }

    /// GW9a: gives each model of `rows` the tags its profile has in the record of
    /// the row's engine. A record that cannot be read is no tags, never a failed
    /// answer, logged once when it begins.
    fn join_model_tags(&self, rows: &mut [GatewayBackend]) {
        let strata = row_name(Engine::Strata, "");
        let mut notes = self.gateway_notes.lock().unwrap_or_else(|e| e.into_inner());
        let [llama_noted, strata_noted] = &mut notes.model_tags_unreadable;
        let read = |engine, noted: &mut bool| {
            let file = super::service::tags_file_in(&self.dirs(), engine);
            let record = read_record(&file);
            if let (Err(error), false) = (&record, *noted) {
                self.notes.record(&crate::strings::fill(
                    "gateway-model-tags-unreadable",
                    &[&file.display(), error],
                ));
            }
            *noted = record.is_err();
            pai_core::ini::parse_sections(&record.unwrap_or_default())
        };
        let llama_record = read(Engine::LlamaCpp, llama_noted);
        let strata_record = read(Engine::Strata, strata_noted);
        for row in rows {
            let record = if row.name.starts_with(&strata) {
                &strata_record
            } else {
                &llama_record
            };
            for model in &mut row.models {
                model.tags = pai_core::model_tags::tags_in(record, &model.profile);
            }
        }
    }

    /// The key hashes, and whether the node is keyless: `true` only when the
    /// record reads with no record in it (the file absent, or parsed with no
    /// section). A record that does not parse is no keys and not keyless
    /// either, logged once when it begins; one that cannot be read is an error.
    /// NK2: the `open` word of `NodeSettings` reads the same function, so the
    /// settings and the answer never disagree on whether the node has keys.
    pub(super) fn gateway_keys(&self) -> Result<(Vec<GatewayKey>, bool), ManagerError> {
        match read_records(&record_path()) {
            Ok(records) => {
                self.note_corrupt(false);
                let keyless = records.is_empty();
                Ok((
                    records
                        .into_iter()
                        .map(|record| GatewayKey {
                            id: record.id,
                            sha256: record.sha256,
                        })
                        .collect(),
                    keyless,
                ))
            }
            // A record that is not UTF-8 is unparsable too (its read says so).
            Err(ManagerError::Invalid(_) | ManagerError::Io(std::io::ErrorKind::InvalidData)) => {
                self.note_corrupt(true);
                Ok((Vec::new(), false))
            }
            Err(e) => Err(e),
        }
    }

    /// One row per instance whose address resolves and whose state the service
    /// manager gives. The record and the pool are read whole, once: an I/O error on
    /// one fails the call, while one instance's render or address never does. The
    /// address of a section carrying `Bind` is that choice resolved over the
    /// machine's interfaces, never the profile's `Hostname` behind it (BL3b); a
    /// section with no `Bind` keeps the first `Hostname` entry's, as the launch
    /// binds it. A pending restart instance that is running answers the launched
    /// address its `applied` record holds beside the digest, any miss the
    /// record's address (13f, [`Self::launched_address`]).
    pub(super) fn gateway_backends(&self) -> Result<Vec<GatewayBackend>, ManagerError> {
        let io = |e: std::io::Error| ManagerError::Io(e.kind());
        let record = read_record(&crate::paths::instances_ini()).map_err(io)?;
        let models_pool = super::service::models_view(
            pai_core::engine::Engine::LlamaCpp,
            &read_record(&crate::paths::engine_config_dir().join("models.ini")).map_err(io)?,
        );
        let llama_version = engine_version(Engine::LlamaCpp);
        let profiles = read_record(&crate::paths::instance_profiles_ini()).map_err(io)?;
        let served = served_profiles(&profiles, &models_pool);
        let ids: BTreeSet<String> = pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| crate::paths::valid_instance_id(id))
            .collect();
        let mut rows = Vec::new();
        for id in ids {
            let Some(cfg) = instance_cfg(&id) else {
                continue;
            };
            let ip = match record_key(&record, &id, "Bind") {
                Some(text) => self.bind_backend_ip(&text),
                None => self.first_host_address(&cfg),
            };
            let Some(ip) = ip else {
                continue;
            };
            let Ok(port) = u16::try_from(cfg.port_or_default()) else {
                continue;
            };
            let ip = if ip.is_unspecified() {
                loopback(ip)
            } else {
                ip
            };
            let Ok(state) = self.service.status(Engine::LlamaCpp, &id) else {
                continue;
            };
            let profile = record_key(&record, &id, "InstanceProfile").unwrap_or_default();
            // 13f: while the instance is pending restart and still running,
            // the row answers the address its `applied` record holds beside
            // the digest, the one the engine it launched still serves, not
            // the record's new address no engine serves yet; any miss answers
            // the record's address by the computation above
            // (ARCHITECTURE.md "The address of an instance pending restart").
            // A stopped row keeps the record's address: it listens nowhere.
            let address = if state == UnitState::Active && self.pending_restart(&id) {
                self.launched_address(Engine::LlamaCpp, &id)
                    .unwrap_or(SocketAddr::new(ip, port))
            } else {
                SocketAddr::new(ip, port)
            };
            let mut models = gateway_models(&id, &profile, &served);
            // A running instance is named by what was launched, never by the
            // files as they are now; a stopped one by what its next start
            // would launch.
            let running = !matches!(state, UnitState::Inactive | UnitState::Failed);
            let applied = running
                .then(|| read_applied(Engine::LlamaCpp, &id))
                .flatten()
                .unwrap_or_default();
            let dir = self.engine_dir(Engine::LlamaCpp);
            let pair = if running {
                applied_digest_of(Engine::LlamaCpp, &id)
            } else {
                pair_digest_in(&dir, &id)
            };
            let serves = read_record(&serves_file(&dir, &id)).unwrap_or_default();
            // `serves@` is of its own pair; else the launch's own lines say it.
            let names = if pair.is_some() && serves.lines().next() == pair.as_deref() {
                named_models(&serves)
            } else {
                named_models(&applied)
            };
            for model in &mut models {
                let said = names.iter().find(|said| said.name == model.name);
                model.config = said.and_then(|said| said.config.clone());
                model.settings = said.and_then(|said| said.settings.clone());
            }
            let (group, startable) = switching(&record, &id, state, &models);
            rows.push(GatewayBackend {
                engine_version: if running {
                    launched_version(&applied)
                } else {
                    llama_version.clone()
                },
                name: row_name(Engine::LlamaCpp, &id),
                address: address.to_string(),
                state: state_name(state).to_string(),
                group,
                startable,
                models,
            });
        }
        rows.extend(self.strata_backends());
        Ok(rows)
    }

    /// One row per Strata instance of Strata's record (S7a, `ARCHITECTURE.md`, "Strata as
    /// the second engine", (5)): named `strata-<id>`, at the record's bind and port, in the
    /// state its service unit gives. Its one model is the served name `strata_serving` gives;
    /// a section whose files do not gather keeps its row with no models. A section with no
    /// usable `Bind` or `Port` has no address and is left out, as an address that does not
    /// resolve is. An Active row answers the address its launch recorded in `applied` when
    /// there is one ([`Self::launched_address`]), the record's otherwise. A record that cannot
    /// be read is logged once and leaves out Strata's rows only; llama.cpp's rows are not
    /// affected.
    fn strata_backends(&self) -> Vec<GatewayBackend> {
        let config = crate::paths::engine_config_dir_of(Engine::Strata);
        let file = config.join("instances.ini");
        let record = match read_record(&file) {
            Ok(text) => {
                self.note_strata_record(&file, None);
                text
            }
            Err(e) => {
                self.note_strata_record(&file, Some(&e));
                return Vec::new();
            }
        };
        let ids: BTreeSet<String> = pai_core::ini::parse_sections(&record)
            .into_iter()
            .map(|section| section.id)
            .filter(|id| crate::paths::valid_instance_id(id))
            .collect();
        let mut rows = Vec::new();
        let version = engine_version(Engine::Strata);
        let interfaces = bind_interfaces(&(self.interfaces)());
        for id in ids {
            let Some(ip) =
                record_key(&record, &id, "Bind").and_then(|text| self.bind_backend_ip(&text))
            else {
                continue;
            };
            let Some(port) = record_key(&record, &id, "Port").and_then(|p| p.parse::<u16>().ok())
            else {
                continue;
            };
            let Ok(state) = self.service.status(Engine::Strata, &id) else {
                continue;
            };
            let address = if state == UnitState::Active {
                self.launched_address(Engine::Strata, &id)
                    .unwrap_or(SocketAddr::new(ip, port))
            } else {
                SocketAddr::new(ip, port)
            };
            let mut models = strata_models(&config, &record, &id);
            // Strata has no pair: a running instance whose inputs are not the
            // launched ones is named by the one model its launch recorded.
            let running = !matches!(state, UnitState::Inactive | UnitState::Failed);
            let applied = running
                .then(|| read_applied(Engine::Strata, &id))
                .flatten()
                .unwrap_or_default();
            let digest = applied_digest_of(Engine::Strata, &id);
            let as_files =
                !running || (digest.is_some() && digest == strata_inputs_now(&id, &interfaces));
            if !as_files {
                let launched = named_models(&applied).into_iter().next();
                for model in &mut models {
                    model.config = launched.as_ref().and_then(|said| said.config.clone());
                    model.settings = launched.as_ref().and_then(|said| said.settings.clone());
                }
            }
            let (group, startable) = switching(&record, &id, state, &models);
            rows.push(GatewayBackend {
                engine_version: if running {
                    launched_version(&applied)
                } else {
                    version.clone()
                },
                name: row_name(Engine::Strata, &id),
                address: address.to_string(),
                state: state_name(state).to_string(),
                group,
                startable,
                models,
            });
        }
        rows
    }

    /// Logs once when Strata's record stops being readable, and again only after it reads.
    fn note_strata_record(&self, file: &std::path::Path, error: Option<&std::io::Error>) {
        let mut notes = self.gateway_notes.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(error) = error {
            if !notes.strata_record_unreadable {
                self.notes.record(&crate::strings::fill(
                    "gateway-strata-record-unreadable",
                    &[&file.display(), error],
                ));
            }
        }
        notes.strata_record_unreadable = error.is_some();
    }

    /// The address of the first `Hostname` entry of `cfg`: a literal IP as it is,
    /// a name through the resolver's first address. `None` when it resolves to
    /// nothing. The other entries are not resolved here.
    fn first_host_address(&self, cfg: &pai_core::server_cfg::ServerConfig) -> Option<IpAddr> {
        let first = pai_core::net_ifaces::parse_hosts(&cfg.hostname_or_default())
            .into_iter()
            .next()?;
        host_ip(&first, &self.resolver)
    }

    /// The address the launch of instance `id` recorded in its `applied` file
    /// beside the pair digest (13f): the host line and the port line. An IP
    /// literal as it is, an unspecified one the loopback of its family, a name
    /// through the resolver's first address, as the record path resolves them
    /// ([`Self::first_host_address`]'s rule). `None` on any miss: no file, no
    /// lines, an unparsable port, a name that resolves to nothing; the row
    /// answers the record's address.
    fn launched_address(&self, engine: Engine, id: &str) -> Option<SocketAddr> {
        let text = read_applied(engine, id)?;
        let mut lines = text.lines().map(str::trim);
        let _digest = lines.next()?;
        let host = lines.next()?;
        let port = lines.next()?.parse::<u16>().ok()?;
        let ip = host_ip(host, &self.resolver)?;
        let ip = if ip.is_unspecified() {
            loopback(ip)
        } else {
            ip
        };
        Some(SocketAddr::new(ip, port))
    }

    /// The address the gateway reaches the instance on when its record section
    /// carries `Bind`: the first address the choice resolves to over the
    /// machine's interfaces, an unspecified one the IPv4 loopback (the
    /// dual-stack `::` socket accepts IPv4, ARCHITECTURE.md "Bind addresses as
    /// a choice, and a dynamic port", what the links and the gateway's backends
    /// use). A choice the grammar refuses, and one that resolves to no address,
    /// are `None`: the row is left out, as an address that does not resolve
    /// already is.
    fn bind_backend_ip(&self, text: &str) -> Option<IpAddr> {
        let bind = pai_core::bind::parse(text).ok()?;
        let ip = pai_core::bind::resolve(&bind, &bind_interfaces(&(self.interfaces)()))
            .into_iter()
            .next()?;
        Some(if ip.is_unspecified() {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        } else {
            ip
        })
    }

    /// Logs once when the record stops parsing, and again only after it parses.
    fn note_corrupt(&self, corrupt: bool) {
        let mut notes = self.gateway_notes.lock().unwrap_or_else(|e| e.into_inner());
        if corrupt && !notes.corrupt_record {
            self.notes
                .record(&crate::strings::t("gateway-keys-unparsable"));
        }
        notes.corrupt_record = corrupt;
    }

    /// Logs once when the answer starts leaving rows out, and again only after
    /// it stops doing so.
    fn note_bounded(&self, bounded: bool) {
        let mut notes = self.gateway_notes.lock().unwrap_or_else(|e| e.into_inner());
        if bounded && !notes.answer_bounded {
            self.notes.record(&crate::strings::fill(
                "gateway-answer-bounded",
                &[&GATEWAY_ANSWER_MAX_BYTES],
            ));
        }
        notes.answer_bounded = bounded;
    }
}

/// The version of `engine` its package installed.
pub(super) fn engine_version(engine: Engine) -> Option<String> {
    let dir = pai_core::bff_cfg::versions_dir_of(engine)?;
    pai_core::versions::installed(&dir, None)
        .into_iter()
        .find(|installed| installed.engine == engine.package())?
        .version
}

/// Whether `key` is left out of a settings hash: a name, a label, a tag, a
/// reference, the address (it moves no speed), or a secret, since the hash goes into the journal and would let a
/// guess of it be tried. Beyond [`is_secret`], a key with `key` or `token` as a
/// word of its own is taken as a secret, so a new one fails safe.
fn left_out(key: &str) -> bool {
    let mut words = String::new();
    let mut lower = false;
    for c in key.chars() {
        if lower && c.is_ascii_uppercase() {
            words.push('-');
        }
        lower = c.is_ascii_lowercase();
        words.push(c.to_ascii_lowercase());
    }
    is_secret(key)
        || words
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == "key" || word == "token")
        || is_name_key(key)
        || ["same-as", "enabled", "tags", "bind", "hostname", "port"]
            .iter()
            .any(|name| key.eq_ignore_ascii_case(name))
}

/// 8 hex digits of a SHA-256 over the keys a model is launched with, the
/// model's own and the server's apart.
fn settings_hash(model: &BTreeMap<String, String>, server: &str) -> String {
    let server = pai_core::ini::parse_sections(server);
    let kept = |keys: &mut dyn Iterator<Item = (&String, &String)>| -> BTreeMap<String, String> {
        keys.filter(|(key, _)| !left_out(key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    };
    let parts = [
        kept(&mut model.iter()),
        kept(&mut server.iter().flat_map(|section| &section.keys)),
    ];
    let mut text = hash(&serde_json::json!(parts).to_string());
    text.truncate(8);
    text
}

/// One `model <configuration> <settings> <served name>` line of `serves@` and
/// `applied`, the name last since it may hold spaces.
pub(super) struct Named {
    pub(super) config: Option<String>,
    pub(super) settings: Option<String>,
    pub(super) name: String,
}

fn model_line(config: &str, settings: &str, name: &str) -> String {
    format!("model {config} {settings} {name}\n")
}

/// The `model` lines of `text`, each value taken only in its own form.
pub(super) fn named_models(text: &str) -> Vec<Named> {
    let id = |value: &str| pai_core::ids::is_generated_id(value).then(|| value.to_string());
    text.lines()
        .filter_map(|line| {
            let mut parts = line.strip_prefix("model ")?.splitn(3, ' ');
            let (config, settings, name) = (parts.next()?, parts.next()?, parts.next()?);
            Some(Named {
                config: id(config),
                settings: id(settings),
                name: name.to_string(),
            })
        })
        .collect()
}

/// The engine version the launch recorded in `applied`.
fn launched_version(applied: &str) -> Option<String> {
    applied
        .lines()
        .find_map(|line| line.strip_prefix("version "))
        .filter(|v| !v.is_empty() && v.len() <= 128 && v.chars().all(|c| !c.is_control()))
        .map(str::to_string)
}

/// The text of `serves@<id>.txt`: the pair's digest, then one line for each
/// model of its `render`, the settings being the render's `[*]` with the
/// model's section over it and the `launch` file's keys.
pub(super) fn serves_text(
    digest: &str,
    render: &str,
    launch: &str,
    profile: &str,
    served: &ServedProfiles,
) -> String {
    let sections = pai_core::ini::parse_sections(render);
    let global: BTreeMap<String, String> = sections
        .iter()
        .filter(|section| section.id == "*")
        .flat_map(|section| section.keys.clone())
        .collect();
    let mut text = format!("{digest}\n");
    for section in sections.iter().filter(|section| section.id != "*") {
        let key = (profile.to_string(), section.id.clone());
        let Some((_, Some(config))) = served.get(&key) else {
            continue;
        };
        let mut keys = global.clone();
        keys.extend(section.keys.clone());
        let settings = settings_hash(&keys, launch);
        text.push_str(&model_line(config, &settings, &section.id));
    }
    text
}

/// The `model` line of what a Strata launch gathered.
pub(super) fn strata_model_line(serving: &crate::manager::StrataServing) -> String {
    model_line(
        &serving.entry,
        &strata_settings(serving),
        &serving.served_name(),
    )
}

/// The settings of the model a Strata instance serves: the model profile's keys,
/// the Shadow's over them, the server profile's apart.
fn strata_settings(serving: &crate::manager::StrataServing) -> String {
    let mut keys = serving.profile.clone();
    keys.extend(serving.shadow_keys.clone());
    settings_hash(&keys, &serving.server_text)
}

/// (instance profile, served name) to (original, configuration id).
pub(super) type ServedProfiles = BTreeMap<(String, String), (String, Option<String>)>;

/// The served name of each Shadow of the instance profile pool `profiles`, mapped
/// to the id of its original model profile (STEP 31), keyed by the instance
/// profile that holds the Shadow and the name: two profiles may serve one name,
/// each for its own original, so an instance is matched within its own profile.
/// The first Shadow of a name in a profile wins, a switched-on one before a
/// switched-off one. With the original goes the id of the Shadow, the model's
/// configuration (SH1), which a switched-off Shadow never gives. Built once per
/// read, so each instance's render is matched against it without a re-scan of the
/// pool.
pub(super) fn served_profiles(profiles: &str, models: &str) -> ServedProfiles {
    let mut served = BTreeMap::new();
    for mut profile in pai_core::instance_profiles::parse(profiles) {
        profile.entries.sort_by_key(|entry| !entry.enabled);
        for entry in profile.entries {
            let Some(original) = entry.same_as else {
                continue;
            };
            // A Shadow without a name of its own is served under its original's
            // served name, else the original's id, as the render writes it
            // (`assign::render_profile`).
            let name =
                pai_core::assign::shadow_served_name(models, entry.name.as_deref(), &original)
                    .unwrap_or_else(|| original.clone());
            served
                .entry((profile.id.clone(), name))
                .or_insert((original, entry.enabled.then_some(entry.model)));
        }
    }
    served
}

/// The one model of the Strata instance `id` of `record` (the record's text), served as
/// `strata_serving` names it under the original's profile id. Nothing when its files do not gather.
pub(super) fn strata_models(config: &std::path::Path, record: &str, id: &str) -> Vec<GatewayModel> {
    let profile = record_key(record, id, "InstanceProfile").unwrap_or_default();
    match crate::manager::strata_serving(config, id, &profile) {
        Ok(serving) => vec![GatewayModel {
            config: Some(serving.entry.clone()),
            settings: Some(strata_settings(&serving)),
            name: serving.served_name(),
            profile: serving.original,
            tags: Vec::new(),
            usage: Some("text".to_string()),
        }],
        Err(_) => Vec::new(),
    }
}

/// The models an instance serves, from its render `models@<id>.ini`: each section
/// is the SERVED name of a model profile (`assign::render_profile`), kept when the
/// pool holds a profile served under that name. The row names the served name and
/// carries the pool's profile id. `[*]` is no model. A render that cannot be read
/// is no models.
pub(super) fn gateway_models(
    id: &str,
    profile: &str,
    served: &ServedProfiles,
) -> Vec<GatewayModel> {
    let render = crate::paths::instance_models(id)
        .and_then(|path| read_record(&path).ok())
        .unwrap_or_default();
    pai_core::ini::parse_sections(&render)
        .into_iter()
        .filter(|section| section.id != "*")
        .filter_map(|section| {
            let (original, config) = served.get(&(profile.to_string(), section.id.clone()))?;
            Some(GatewayModel {
                config: config.clone(),
                settings: None,
                name: section.id.clone(),
                profile: original.clone(),
                tags: Vec::new(),
                usage: Some(pai_core::gateway_cfg::model_use(&render, &section.id).to_string()),
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "gateway_tests.rs"]
mod tests;
