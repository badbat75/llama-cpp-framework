//! The switcher in the manager (ARCHITECTURE.md "The `Switcher` in the manager"): `EngineSync`,
//! the thread's round, and the manager as the switcher's node. Lock order: the switcher's mutex,
//! then `writing`; the switcher's mutex is held for no HTTP call and no record.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pai_core::client::InstanceSwitching;
use pai_core::engine::Engine;
use pai_core::gateway_cfg::{figures, row_name, row_of};
use serde_json::{json, Value};

use super::gateway::{gateway_models, served_profiles, strata_models, switching};
use super::service::{
    models_view, read_record, record_key, rekeying_refusal, AsRequester, Authority, Manager,
    ManagerError, Resolver, ServiceControl, ServiceError,
};
use super::switcher::{
    Answer, Figures, Member, Node, Record, Report, Slots, Switcher, Verdict, Want,
};

/// The bytes of one report.
const REPORT_MAX_BYTES: usize = 64 * 1024;
const SESSION_MAX_CHARS: usize = 64;
/// The key ids one record names.
const RECORD_KEYS: usize = 16;
/// The thread's pace with nothing wanted and no switch under way, in seconds.
const IDLE_PACE: u32 = 5;
const SLOTS_TIMEOUT: Duration = Duration::from_secs(2);
const SLOTS_MAX_BYTES: usize = 1024 * 1024;
/// How long the record of an engine's upgrade counts: an older one was left by a killed install.
const UPGRADE_HOLD: Duration = Duration::from_secs(30 * 60);

/// The node's one switcher, in memory only, and its clock.
pub(super) struct Switching {
    clock: Box<dyn Fn() -> Duration + Send + Sync>,
    /// Made at the first use, so that its epoch starts at the clock in place then.
    state: Mutex<Option<Switcher>>,
    /// What the rows show, left after each use of the switcher under a lock of its own: a
    /// start waits for `writing` with the switcher held, and the rows must still answer.
    shown: Mutex<Option<InstanceSwitching>>,
    /// The answer's `hold`: the gateway's figures of the file as last read.
    hold: Mutex<Value>,
}

impl Default for Switching {
    /// The wall clock read once plus the monotonic time since.
    fn default() -> Self {
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let started = Instant::now();
        Switching {
            clock: Box::new(move || wall + started.elapsed()),
            state: Mutex::new(None),
            shown: Mutex::new(None),
            hold: Mutex::new(hold_of("")),
        }
    }
}

/// The switcher's `Node` over the manager.
pub struct ManagerNode<'a, S: ServiceControl, A: Authority, R: Resolver>(&'a Manager<S, A, R>);

impl<S: ServiceControl, A: Authority, R: Resolver> Node for ManagerNode<'_, S, A, R> {
    fn members(&self) -> Result<Vec<Member>, ServiceError> {
        self.0.switch_members()
    }
    fn start(&mut self, name: &str) -> Result<(), ServiceError> {
        let (_, id) = row_of(name).ok_or_else(|| ServiceError(name.to_string()))?;
        self.0
            .start_unit(id)
            .map_err(|e| ServiceError(format!("{e:?}")))
    }
    fn stop(&mut self, name: &str) -> Result<(), ServiceError> {
        let (engine, id) = row_of(name).ok_or_else(|| ServiceError(name.to_string()))?;
        self.0.service.stop(engine, id)
    }
}

/// The members already read, so that nothing is read under the switcher's mutex but by a start.
struct Snapshot<'a, S: ServiceControl, A: Authority, R: Resolver> {
    members: Result<Vec<Member>, ServiceError>,
    node: ManagerNode<'a, S, A, R>,
}

impl<S: ServiceControl, A: Authority, R: Resolver> Node for Snapshot<'_, S, A, R> {
    fn members(&self) -> Result<Vec<Member>, ServiceError> {
        self.members.clone()
    }
    fn start(&mut self, name: &str) -> Result<(), ServiceError> {
        self.node.start(name)
    }
    fn stop(&mut self, name: &str) -> Result<(), ServiceError> {
        self.node.stop(name)
    }
}

/// The `/slots` answers of one round.
struct Probed(BTreeMap<String, bool>);

impl Slots for Probed {
    fn is_processing(&self, name: &str) -> Option<bool> {
        self.0.get(name).copied()
    }
}

/// The engines' own `/slots`, at the address of the gateway's row.
struct EngineSlots<'a, S: ServiceControl, A: Authority, R: Resolver>(&'a Manager<S, A, R>);

impl<S: ServiceControl, A: Authority, R: Resolver> Slots for EngineSlots<'_, S, A, R> {
    fn is_processing(&self, name: &str) -> Option<bool> {
        let busy = self
            .0
            .gateway_backends()
            .ok()
            .and_then(|rows| rows.into_iter().find(|row| row.name == name))
            .and_then(|row| row.address.parse().ok())
            .is_some_and(slots_busy);
        Some(busy)
    }
}

impl<S: ServiceControl, A: Authority, R: Resolver> Manager<S, A, R> {
    /// `EngineSync`: the report's JSON text in, the answer's JSON text out.
    pub fn engine_sync<W: AsRequester>(
        &self,
        who: &W,
        report: &str,
    ) -> Result<String, ManagerError> {
        let who = who.as_requester();
        if who.principal.is_some() || !self.authority.is_gateway(&who.caller) {
            return Err(ManagerError::NotAuthorized);
        }
        let report =
            parse_report(report).ok_or(ManagerError::Io(std::io::ErrorKind::InvalidData))?;
        self.read_figures();
        let node = Snapshot {
            members: self.switch_members(),
            node: self.switch_node(),
        };
        let answer = self.switcher(|now, s| s.report(now, &report, &node));
        let mut answer = answer_json(&answer);
        answer["hold"] = self
            .switching
            .hold
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        Ok(answer.to_string())
    }

    /// The switcher's clock, in place of the wall clock at the start plus the monotonic time.
    pub fn with_switch_clock(
        mut self,
        clock: impl Fn() -> Duration + Send + Sync + 'static,
    ) -> Self {
        self.switching.clock = Box::new(clock);
        self
    }

    /// `f` on the switcher, under its mutex, at the clock's instant.
    fn switcher<T>(&self, f: impl FnOnce(Duration, &mut Switcher) -> T) -> T {
        let mut state = self
            .switching
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let now = (self.switching.clock)();
        let switcher = state.get_or_insert_with(|| Switcher::new(now));
        let answer = f(now, switcher);
        let id = |name: String| row_of(&name).map(|(_, id)| id.to_string());
        let shown = switcher.shown(now).and_then(|shown| {
            Some(InstanceSwitching {
                phase: shown.phase.to_string(),
                target: id(shown.target)?,
                stopping: shown.stopping.into_iter().filter_map(id).collect(),
            })
        });
        *self
            .switching
            .shown
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = shown;
        answer
    }

    /// Hands the switcher the figures of `gateway.ini`, read outside its mutex. No file:
    /// the defaults. A file that cannot be read: the figures it had.
    fn read_figures(&self) {
        let path = crate::paths::system_config_dir().join("gateway.ini");
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(_) => return,
        };
        *self
            .switching
            .hold
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = hold_of(&text);
        self.switcher(|_, s| s.set_figures(figures_of(&text)));
    }

    /// The switch the rows show.
    pub(super) fn shown_switch(&self) -> Option<InstanceSwitching> {
        self.switching
            .shown
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Tells the switcher that a person asked to stop the instance.
    pub(super) fn person_stopped(&self, engine: Engine, id: &str) {
        self.switcher(|_, s| s.person_stopped(&row_name(engine, id)));
    }

    /// One round of the switcher's thread.
    pub fn switch_round(&self, slots: &dyn Slots) {
        self.read_figures();
        let read = || {
            // With no switch under way and nothing marked there is nothing to start.
            if self.switcher(|_, s| s.is_idle()) && !any_marked() {
                Ok(Vec::new())
            } else {
                self.switch_members()
            }
        };
        let Ok(mut members) = read() else {
            return;
        };
        let probes = self.switcher(|now, s| s.probes(now, &members));
        let mut probed = BTreeMap::new();
        if !probes.is_empty() {
            for name in probes {
                if let Some(busy) = slots.is_processing(&name) {
                    probed.insert(name, busy);
                }
            }
            let Ok(again) = read() else {
                return;
            };
            members = again;
        }
        let mut node = Snapshot {
            members: Ok(members),
            node: self.switch_node(),
        };
        let records = self.switcher(|now, s| {
            s.step(now, &mut node, &Probed(probed));
            s.take_records()
        });
        for record in records {
            self.action_log.record(&record_line(&record));
        }
    }

    /// The switcher's thread: a round each second while a profile is wanted or a switch is
    /// under way, else each [`IDLE_PACE`]. A round that panics is logged, and the next runs.
    pub fn run_switcher(&self) {
        let slots = EngineSlots(self);
        let mut waited = IDLE_PACE;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            waited = waited.saturating_add(1);
            if waited < IDLE_PACE && !self.switcher(|_, s| s.is_busy()) {
                continue;
            }
            waited = 0;
            let round = std::panic::AssertUnwindSafe(|| self.switch_round(&slots));
            if std::panic::catch_unwind(round).is_err() {
                self.notes
                    .record(&crate::strings::t("switcher-round-panicked"));
            }
        }
    }

    pub fn switch_node(&self) -> ManagerNode<'_, S, A, R> {
        ManagerNode(self)
    }

    /// Every instance of both records. One record or unit state that cannot be read fails
    /// the whole read: a member left out would not be stopped. An upgrade of an engine fails it
    /// too, looked at after the states, so that none its package has stopped is taken as free.
    fn switch_members(&self) -> Result<Vec<Member>, ServiceError> {
        let read = |path: std::path::PathBuf| {
            read_record(&path).map_err(|e| ServiceError(format!("{}: {e}", path.display())))
        };
        let mut members = Vec::new();
        for engine in [Engine::LlamaCpp, Engine::Strata] {
            let config = crate::paths::engine_config_dir_of(engine);
            let record = read(config.join("instances.ini"))?;
            let ids = instance_ids(&record);
            if ids.is_empty() {
                continue;
            }
            let served = match engine {
                Engine::LlamaCpp => served_profiles(
                    &read(crate::paths::instance_profiles_ini())?,
                    &models_view(engine, &read(config.join("models.ini"))?),
                ),
                Engine::Strata => BTreeMap::new(),
            };
            for id in ids {
                let state = self.service.status(engine, &id)?;
                let models = match engine {
                    Engine::LlamaCpp => {
                        let profile =
                            record_key(&record, &id, "InstanceProfile").unwrap_or_default();
                        gateway_models(&id, &profile, &served)
                    }
                    Engine::Strata => strata_models(&config, &record, &id),
                };
                let (group, _) = switching(&record, &id, state, &models);
                members.push(Member {
                    name: row_name(engine, &id),
                    group,
                    gateway_start: record_key(&record, &id, "GatewayStart").as_deref()
                        == Some("true"),
                    rekeying: rekeying_refusal(&record, &id).is_some(),
                    profiles: models.into_iter().map(|m| m.profile).collect(),
                    state,
                });
            }
        }
        // Either engine's holds every switch: a group may hold instances of both.
        let records = [
            Some(crate::paths::llama_upgrade_record()),
            crate::paths::strata_upgrade_record(),
        ];
        if let Some(record) = records.iter().flatten().find(|record| upgrading(record)) {
            return Err(ServiceError(record.display().to_string()));
        }
        Ok(members)
    }
}

/// Whether the package's record at `path` holds the switches. One dated ahead of the clock does
/// not; a look that fails for another reason than "not found" does.
fn upgrading(path: &std::path::Path) -> bool {
    match std::fs::metadata(path).and_then(|file| file.modified()) {
        Ok(modified) => SystemTime::now()
            .duration_since(modified)
            .is_ok_and(|age| age < UPGRADE_HOLD),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// The manager's figures in the text of `gateway.ini`.
fn figures_of(text: &str) -> Figures {
    Figures::of(figures(text).switch.map(|figure| figure.effective))
}

/// The gateway's figures in the text of `gateway.ini`, as the answer gives them.
fn hold_of(text: &str) -> Value {
    let [_, _, _, close, _, _, wait, held, retry_after] =
        figures(text).switch.map(|figure| figure.effective);
    json!({"close": close, "wait": wait, "held": held, "retry_after": retry_after})
}

fn instance_ids(record: &str) -> BTreeSet<String> {
    pai_core::ini::parse_sections(record)
        .into_iter()
        .map(|section| section.id)
        .filter(|id| crate::paths::valid_instance_id(id))
        .collect()
}

/// Whether a record marks an instance a request may start; a record that cannot be read
/// counts as marked, for the full read to fail on it.
fn any_marked() -> bool {
    [Engine::LlamaCpp, Engine::Strata]
        .into_iter()
        .any(|engine| {
            let path = crate::paths::engine_config_dir_of(engine).join("instances.ini");
            read_record(&path).map_or(true, |record| {
                instance_ids(&record)
                    .iter()
                    .any(|id| record_key(&record, id, "GatewayStart").as_deref() == Some("true"))
            })
        })
}

/// The report, or `None` for one over its bounds or of another shape: refused whole.
fn parse_report(text: &str) -> Option<Report> {
    if text.len() > REPORT_MAX_BYTES {
        return None;
    }
    let value: Value = serde_json::from_str(text).ok()?;
    let session = value["session"].as_str()?;
    if session.len() > SESSION_MAX_CHARS || !session.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        return None;
    }
    let wanted = value["wanted"].as_array()?.iter().map(|want| {
        let key_id = match &want["key_id"] {
            Value::Null => None,
            key => {
                let key = key.as_str()?;
                if key.len() != 8 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                Some(key.to_string())
            }
        };
        Some(Want {
            profile: want["profile"].as_str()?.to_string(),
            key_id,
        })
    });
    let in_flight = value["in_flight"]
        .as_object()?
        .iter()
        .map(|(name, count)| Some((name.clone(), count.as_u64()?)));
    let queued = match &value["queued"] {
        Value::Null => 0,
        queued => queued.as_u64()?,
    };
    let idle = match &value["idle"] {
        Value::Null => BTreeMap::new(),
        idle => idle
            .as_object()?
            .iter()
            .map(|(name, age)| Some((name.clone(), age.as_u64()?)))
            .collect::<Option<_>>()?,
    };
    Some(Report {
        session: session.to_string(),
        epoch: value["epoch"].as_u64()?,
        wanted: wanted.collect::<Option<_>>()?,
        in_flight: in_flight.collect::<Option<_>>()?,
        queued,
        idle,
    })
}

fn answer_json(answer: &Answer) -> Value {
    let verdicts: Vec<Value> = answer
        .verdicts
        .iter()
        .map(|(profile, verdict)| {
            let (word, key, retry_after) = match verdict {
                Verdict::Ready => ("ready", None, None),
                Verdict::Wait => ("wait", None, None),
                Verdict::Refused { key, retry_after } => {
                    ("refused", Some(*key), Some(*retry_after))
                }
            };
            json!({"profile": profile, "verdict": word, "key": key, "retry_after": retry_after})
        })
        .collect();
    json!({"epoch": answer.epoch, "closed": answer.closed, "verdicts": verdicts})
}

/// The action log's line of a switch, literal text like every record of it.
fn record_line(record: &Record) -> String {
    let id = |name: &str| row_of(name).map_or(name, |(_, id)| id).to_string();
    let mut keys: Vec<String> = record.keys.iter().take(RECORD_KEYS).cloned().collect();
    if record.keys.len() > RECORD_KEYS {
        keys.push(format!("+{}", record.keys.len() - RECORD_KEYS));
    }
    let mut stopped: Vec<String> = record.stopped.iter().map(|name| id(name)).collect();
    for list in [&mut keys, &mut stopped] {
        if list.is_empty() {
            list.push("-".to_string());
        }
    }
    format!(
        "action=\"switch\" target=\"{}\" keys=\"{}\" stopped=\"{}\" outcome={}",
        id(&record.target),
        keys.join(","),
        stopped.join(","),
        record.outcome
    )
}

/// Whether the engine at `address` is processing a request: `/v1/models`, then `/slots` of the
/// loaded models, all under one deadline. No usable answer counts as idle.
pub fn slots_busy(address: SocketAddr) -> bool {
    let deadline = Instant::now() + SLOTS_TIMEOUT;
    let get = |path: &str| -> Option<Value> {
        let left = deadline.checked_duration_since(Instant::now())?;
        let answer = pai_core::http::get_capped(address, path, left, SLOTS_MAX_BYTES)?;
        (answer.status == 200)
            .then(|| serde_json::from_str(&answer.body).ok())
            .flatten()
    };
    let Some(listing) = get("/v1/models") else {
        return false;
    };
    let loaded = listing["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|model| model["status"]["value"] == "loaded")
        .filter_map(|model| model["id"].as_str());
    for model in loaded {
        let slots = get(&format!("/slots?model={}&autoload=false", encoded(model)));
        let busy = slots
            .as_ref()
            .and_then(Value::as_array)
            .is_some_and(|slots| slots.iter().any(|slot| slot["is_processing"] == true));
        if busy {
            return true;
        }
    }
    false
}

/// A query value, percent-encoded: the id is the engine's own word.
fn encoded(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
#[path = "engine_sync_tests.rs"]
mod tests;
