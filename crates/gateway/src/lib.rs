//! pai-gateway's library (ARCHITECTURE.md, "The gateway (R11", GW3a): the pull of
//! the source's answer and the last good one, the key check, the probes of the
//! backends and `GET /v1/models`.

#[cfg(unix)]
mod admin;
#[cfg(all(unix, test))]
#[path = "admin_tests.rs"]
mod admin_tests; // GS111g2
mod affinity;
mod auth;
mod balance;
mod client;
mod comments;
#[cfg(test)]
#[path = "gw5_review_tests.rs"]
mod gw5_review_tests; // GW5 review
mod hold;
mod keepalive;
#[cfg(test)]
#[path = "keepalive_tests.rs"]
mod keepalive_tests; // GQ7a
mod line;
pub use keepalive::Keepalive;
pub mod listener;
mod log;
pub mod manager;
mod metrics;
mod probe;
mod relay;
mod router;
pub mod run;
mod speed;
#[cfg(test)]
#[path = "speed_tests.rs"]
mod speed_tests; // LT1b
mod state;
mod sync;
#[cfg(all(unix, test))]
#[path = "synopsis_tests.rs"]
mod synopsis_tests; // GS111g1
mod traffic;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{BuildHasher, RandomState};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use pai_core::client::{ClientError, GatewayConfig};
use pai_core::gateway_cfg::switch_key_of;

use affinity::Affinity;
use balance::Load;
use line::RequestLine;
use probe::{Health, Outcome};
use state::{Answer, Backend, BackendState};

/// The bound one probe of a backend may take, as the design gives it.
const DEFAULT_PROBE_BOUND: Duration = Duration::from_secs(2);

/// The most `SwitchHeld` allows: what the connections cap reserves, fixed at the start.
const MOST_HELD: usize = switch_key_of("switchHeld").highest as usize;

/// The bounds of the relay and of the listener (ARCHITECTURE.md, "The relay" and
/// "The listener"). `Limits::DESIGN` holds the design's figures; a test injects
/// smaller ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub body_bytes: usize,
    pub body_time: Duration,
    pub in_flight: usize,
    /// How many requests may wait for a place (GQ1a); 0 answers 429 at once.
    pub queue_length: usize,
    /// The longest a request waits for a place before it is answered 429 (GQ1a).
    pub queue_wait: Duration,
    pub connect: Duration,
    pub first_byte: Duration,
    pub header_timeout: Duration,
    pub max_head: usize,
    pub connections: usize,
    pub stop_grace: Duration,
    /// How long a write to a client may make no progress before its connection ends.
    pub stall: Duration,
    /// The idle time after which a conversation's sticky entry is forgotten
    /// (`AffinityTtl`, GW5c).
    pub affinity_ttl: Duration,
    /// The TCP keepalive set on every accepted socket and on the backend's
    /// (GQ7a); `None` is the switch off, whatever the three figures say.
    pub keepalive: Option<Keepalive>,
    /// How many requests may be held for an engine switch without a place (GW7a2);
    /// one more is answered 429. The manager's figure, once given, replaces this one
    /// and the two that follow.
    pub held: usize,
    /// The longest a request is held, from its arrival.
    pub hold: Duration,
    /// How long a request held by a close keeps its place.
    pub close_grace: Duration,
    /// How long with no good `EngineSync` answer before nothing stays closed and
    /// nothing held; the longest a request arriving then is held.
    pub manager_silence: Duration,
    /// How long after its arrival a streaming request still held is answered 200.
    pub stream_after: Duration,
    /// The pace of the comments that keep it alive after that.
    pub comment_every: Duration,
}

impl Limits {
    pub const DESIGN: Limits = Limits {
        body_bytes: 32 * 1024 * 1024,
        body_time: Duration::from_secs(60),
        in_flight: 32,
        queue_length: 256,
        queue_wait: Duration::from_secs(30),
        connect: Duration::from_secs(2),
        first_byte: Duration::from_secs(3600),
        header_timeout: Duration::from_secs(30),
        max_head: 64 * 1024,
        // in_flight + queue_length + the most held + 32: the routes that take no
        // place, like GET /v1/models and /health, get the 32 (GQ1).
        connections: 32 + 256 + MOST_HELD + 32,
        stop_grace: Duration::from_secs(5),
        stall: Duration::from_secs(30),
        affinity_ttl: Duration::from_secs(3600),
        keepalive: Some(Keepalive {
            idle: Duration::from_secs(30),
            interval: Duration::from_secs(10),
            count: 3,
        }),
        held: 16,
        hold: Duration::from_secs(15 * 60),
        close_grace: Duration::from_secs(5),
        manager_silence: Duration::from_secs(15),
        stream_after: Duration::from_secs(10),
        comment_every: Duration::from_secs(15),
    };
}

/// Where the gateway reads its configuration: the manager's `GatewayConfig`
/// (GW3b wires the real client).
pub trait Source: Send + Sync {
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError>;

    /// The manager's `EngineSync`: the report in, the answer out, both JSON text.
    fn engine_sync(&self, _report: &str) -> Result<String, ClientError> {
        Err(ClientError::Unavailable)
    }
}

/// Where the gateway's log lines go: one line per event, without a newline.
pub trait LogSink: Send + Sync {
    fn line(&self, line: &str);
}

/// The gateway: its answer, the health of its backends and its log. The router
/// shares the state, so a pull or a probe is seen by the requests after it.
pub struct Gateway {
    probe_bound: Duration,
    shared: Arc<Shared>,
}

/// The state every request and probe reads and writes.
pub(crate) struct Shared {
    log: Arc<dyn LogSink>,
    limits: Limits,
    /// The places of in-flight relayed requests, one permit each.
    places: Arc<tokio::sync::Semaphore>,
    /// The tickets of the queue over the places (GQ1a): one permit per request
    /// that waits for a place, `queue_length` of them.
    queue: Arc<tokio::sync::Semaphore>,
    /// The requests waiting for a place now.
    waiting: AtomicUsize,
    /// The requests held for an engine now.
    holding: AtomicUsize,
    /// Told at each change a held request is judged by: a pull, a probe, a sync.
    changed: tokio::sync::watch::Sender<()>,
    /// Asks the driver for a sync at once: a profile is newly wanted, or no longer.
    sync_asked: tokio::sync::Notify,
    /// The conversation key's hash state (GW5): per-process random, used where
    /// there is no table lock, so the scan of a body never blocks `choose`, the
    /// metrics and the probes.
    keyer: RandomState,
    table: Mutex<Table>,
    /// The note of the last failed pull, logged when it changes.
    source_note: Mutex<Option<&'static str>>,
    /// The `EngineSync` session, drawn at the gateway's start.
    session: String,
    /// The pulls started, which numbers each one.
    pulls: AtomicU64,
    /// Asks the driver for a pull at once.
    pull_asked: tokio::sync::Notify,
    /// The live traffic (traffic.rs), under its own lock.
    traffic: traffic::Traffic,
    /// The live charts' points (speed.rs), under their own lock.
    charts: speed::Charts,
}

/// The answer and the health of its backends, under one lock: a pull replaces the
/// answer and forgets the health it no longer keeps in the same step.
#[derive(Default)]
struct Table {
    answer: Option<Arc<Answer>>,
    health: HashMap<String, Health>,
    next_generation: u64,
    /// What this gateway has in flight at each backend, by name (balance.rs).
    load: HashMap<String, Load>,
    /// Counts the choices made: the order in which backends were served.
    served: u64,
    /// The metrics registry (ARCHITECTURE.md, "Metrics").
    metrics: metrics::Registry,
    /// When the source's answer was installed: the age of the configuration.
    installed: Option<Instant>,
    /// What a request's line adds of what serves it, of the installed answer.
    said: HashMap<(String, String), state::Served>,
    /// The sticky table of the conversations (GW5, read and written by `choose`).
    affinity: Affinity,
    /// What the manager's last `EngineSync` answers said (sync.rs).
    gate: sync::Gate,
    /// The held requests by the profile and key id they want (hold.rs).
    wants: BTreeMap<(String, Option<String>), usize>,
    /// The held requests that gave their place back (hold.rs).
    held_slots: usize,
}

impl Gateway {
    /// A gateway with no answer yet, and the probe bound of the design.
    pub fn new(log: Arc<dyn LogSink>) -> Gateway {
        let keyer = RandomState::new();
        let session = format!("{:016x}", keyer.hash_one("engine-sync"));
        Gateway {
            probe_bound: DEFAULT_PROBE_BOUND,
            shared: Arc::new(Shared {
                log,
                limits: Limits::DESIGN,
                places: Arc::new(tokio::sync::Semaphore::new(Limits::DESIGN.in_flight)),
                queue: Arc::new(tokio::sync::Semaphore::new(Limits::DESIGN.queue_length)),
                waiting: AtomicUsize::new(0),
                holding: AtomicUsize::new(0),
                changed: tokio::sync::watch::Sender::new(()),
                sync_asked: tokio::sync::Notify::new(),
                keyer,
                table: Mutex::new(Table::default()),
                source_note: Mutex::new(None),
                session,
                pulls: AtomicU64::new(0),
                pull_asked: tokio::sync::Notify::new(),
                traffic: traffic::Traffic::default(),
                charts: speed::Charts::default(),
            }),
        }
    }

    /// The relay's bounds. It is called right after `new`, before the gateway is shared.
    pub fn with_limits(mut self, limits: Limits) -> Gateway {
        let shared = Arc::get_mut(&mut self.shared).expect("the limits are set before sharing");
        shared.limits = limits;
        shared.places = Arc::new(tokio::sync::Semaphore::new(limits.in_flight));
        shared.queue = Arc::new(tokio::sync::Semaphore::new(limits.queue_length));
        // GW5c: the sticky table idles out at the limits' TTL, the file's
        // `AffinityTtl`; the table is empty here, so rebuilding it loses none.
        shared
            .table
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .affinity = Affinity::with_ttl(limits.affinity_ttl);
        self
    }

    /// The requests waiting for a place now (GQ1a's seam for the tests).
    pub fn queued(&self) -> usize {
        self.shared.waiting.load(Ordering::SeqCst)
    }

    /// The requests held for an engine now, those of a close included (GW7a2's
    /// seam for the tests).
    pub fn held(&self) -> usize {
        self.shared.holding.load(Ordering::SeqCst)
    }

    /// The traffic frames built so far (LT1's seam for the tests).
    pub fn traffic_frames(&self) -> u64 {
        self.shared.traffic.built.load(Ordering::SeqCst)
    }

    /// The next `EngineSync` report, as JSON text.
    pub fn sync_report(&self) -> String {
        self.sync_report_at(Instant::now())
    }

    /// The report as at `now`, the instant the age of a backend's last request is told at.
    pub fn sync_report_at(&self, now: Instant) -> String {
        self.shared.sync_report(now)
    }

    /// Applies what one `EngineSync` call gave at `now`.
    pub fn apply_sync(&self, result: Result<String, ClientError>, now: Instant) {
        self.shared.apply_sync(result, now);
    }

    /// The bound one probe of a backend may take.
    pub fn with_probe_bound(mut self, bound: Duration) -> Gateway {
        self.probe_bound = bound;
        self
    }

    /// One pull of the source: a good answer replaces the last, a bad one or a
    /// failed call keeps it.
    pub fn pull(&self, source: &dyn Source) {
        let seq = self.start_pull();
        self.apply_pulled(seq, source.gateway_config());
    }

    /// The number of a pull about to be made.
    pub(crate) fn start_pull(&self) -> u64 {
        self.shared.pulls.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Applies the result of the pull `seq`: a good answer replaces the last; a failed call or
    /// a bad answer keeps it, and is noted.
    pub(crate) fn apply_pulled(&self, seq: u64, result: Result<GatewayConfig, ClientError>) {
        match result {
            Err(ClientError::NotAuthorized) => self.shared.source_failed("refused"),
            Err(_) => self.shared.source_failed("no reply"),
            Ok(config) => match Answer::from_config(&config) {
                None => self.shared.source_failed("bad answer"),
                Some(answer) => {
                    let said = state::said(&config);
                    self.shared.install_pulled(seq, answer, said)
                }
            },
        }
    }

    /// Notes a pull that has not answered in time; its late answer still applies.
    pub(crate) fn no_reply(&self) {
        self.shared.source_failed("no reply");
    }

    /// The names of the backends whose row is new or reset and not probed since:
    /// the rows `probe_due` probes at once.
    pub fn due_rows(&self) -> Vec<String> {
        let table = self.shared.lock();
        let Some(answer) = table.answer.clone() else {
            return Vec::new();
        };
        answer
            .backends
            .iter()
            .filter(|backend| backend.state == BackendState::Running)
            .filter(|backend| {
                table
                    .health
                    .get(&backend.name)
                    .is_none_or(|health| health.address != backend.address || health.is_fresh())
            })
            .map(|backend| backend.name.clone())
            .collect()
    }

    /// One probe of the rows `due_rows` names, at once, without waiting for the
    /// next round.
    pub async fn probe_due(&self) {
        let targets = self.shared.take_targets(false);
        self.probe(targets).await;
    }

    /// One round of the probes of every running backend (the design's every 10 s).
    /// A round may overlap another: a probe lands only on the health it started on.
    pub async fn probe_round(&self) {
        let targets = self.shared.take_targets(true);
        self.probe(targets).await;
    }

    async fn probe(&self, targets: Vec<(String, SocketAddr, u64)>) {
        let mut probes = tokio::task::JoinSet::new();
        for (name, address, generation) in targets {
            let shared = self.shared.clone();
            let bound = self.probe_bound;
            probes.spawn(async move {
                let strata = name.starts_with(pai_core::gateway_cfg::STRATA_ROW_PREFIX);
                let outcome = probe::probe_once(address, bound, strata).await;
                shared.finish_probe(&name, address, generation, outcome);
            });
        }
        while probes.join_next().await.is_some() {}
    }

    /// The HTTP router: the key check, `GET /v1/models` and the relay.
    pub fn router(&self) -> axum::Router {
        router::router(self.shared.clone())
    }
}

/// A request waiting for a place (GQ1a): it counts in [`Gateway::queued`] from
/// the wait's start to its end, however the wait ends (the place comes, the wait
/// ends, the request is cut), and its line gains the time waited.
pub(crate) struct Waiter<'a> {
    shared: Arc<Shared>,
    line: &'a mut RequestLine,
    started: Instant,
}

impl<'a> Waiter<'a> {
    pub(crate) fn new(shared: Arc<Shared>, line: &'a mut RequestLine) -> Waiter<'a> {
        shared
            .waiting
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Waiter {
            shared,
            line,
            started: Instant::now(),
        }
    }
}

impl Drop for Waiter<'_> {
    fn drop(&mut self) {
        self.shared
            .waiting
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        self.line.queued_ms = Some(self.started.elapsed().as_millis());
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn current(&self) -> Option<Arc<Answer>> {
        self.lock().answer.clone()
    }

    /// An answer stored as no pull's.
    #[cfg(test)]
    fn install(&self, answer: Answer) {
        self.install_pulled(0, answer, HashMap::new());
    }

    /// Stores `answer` under the health lock, and forgets the health of every row
    /// it no longer has as running at the same address. Logs the auth mode when
    /// it changes, the first answer included. A health row that stopped or moved
    /// is not a backend gone down, and logs nothing.
    fn install_pulled(
        &self,
        seq: u64,
        answer: Answer,
        said: HashMap<(String, String), state::Served>,
    ) {
        let open = answer.keyless;
        let mut table = self.lock();
        let mode_changed = table
            .answer
            .as_ref()
            .is_none_or(|previous| previous.keyless != open);
        table.health.retain(|name, health| {
            answer.backends.iter().any(|backend| {
                backend.name == *name
                    && backend.address == health.address
                    && backend.state == BackendState::Running
            })
        });
        table.answer = Some(Arc::new(answer));
        table.said = said;
        table.installed = Some(Instant::now());
        table.gate.pulled(seq);
        drop(table);
        self.changed.send_replace(());
        *self.source_note.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if mode_changed {
            self.log.line(&log::auth_mode(open));
        }
    }

    /// Notes a failed pull, and logs the note when it changes.
    fn source_failed(&self, note: &'static str) {
        let mut current = self.source_note.lock().unwrap_or_else(|e| e.into_inner());
        let changed = *current != Some(note);
        *current = Some(note);
        drop(current);
        if changed {
            self.log.line(&log::source(note));
        }
    }

    /// Feeds the metrics registry from an ended request's line: the same guard
    /// that writes the log line feeds both, so a request is in the text or in
    /// neither (ARCHITECTURE.md, "Metrics").
    fn record(&self, rec: metrics::Record) {
        let table = self.lock();
        table.metrics.record(table.answer.as_deref(), rec);
    }

    /// The conversation's key of one request (GW5): `None` when the route names
    /// no part of a conversation, or the body holds no first user message. The
    /// scan of the body and the hash run on `keyer`, under no lock: the body can
    /// be as long as `body_bytes`, and the table lock serves the requests, the
    /// metrics and the probes (GW5 review).
    pub(crate) fn conversation_key(
        &self,
        api_key_id: &str,
        model: &str,
        path: &str,
        body: &[u8],
    ) -> Option<affinity::ConversationKey> {
        affinity::key_of(&self.keyer, api_key_id, model, path, body)
    }

    /// The running backends to probe, each with the address and generation its
    /// health is held under: every one (`all`), or only the new and reset ones.
    /// Every target's row is taken, so it is no longer fresh.
    fn take_targets(&self, all: bool) -> Vec<(String, SocketAddr, u64)> {
        let mut table = self.lock();
        let Some(answer) = table.answer.clone() else {
            return Vec::new();
        };
        let mut targets = Vec::new();
        for backend in answer
            .backends
            .iter()
            .filter(|b| b.state == BackendState::Running)
        {
            let moved = table
                .health
                .get(&backend.name)
                .is_none_or(|health| health.address != backend.address);
            if moved {
                let generation = table.next_generation;
                table.next_generation += 1;
                table.health.insert(
                    backend.name.clone(),
                    Health::new(backend.address, generation),
                );
            }
            if let Some(health) = table.health.get_mut(&backend.name) {
                let fresh = health.take_fresh();
                if all || fresh {
                    targets.push((backend.name.clone(), backend.address, health.generation()));
                }
            }
        }
        targets
    }

    /// Applies one probe to the health of `name`, when that health is still the
    /// one the probe started on: the same address and generation. Logs a change of
    /// class after the lock is released.
    fn finish_probe(&self, name: &str, address: SocketAddr, generation: u64, outcome: Outcome) {
        let mut table = self.lock();
        let Some(health) = table.health.get_mut(name) else {
            return;
        };
        if health.address != address || health.generation() != generation {
            return;
        }
        let transition = health.apply(outcome);
        drop(table);
        self.changed.send_replace(());
        if let Some(up) = transition {
            self.log.line(&log::backend(name, up));
        }
    }

    /// The names `GET /v1/models` lists: the union of each running backend's
    /// routable names.
    fn listed(&self) -> BTreeSet<String> {
        let table = self.lock();
        let Some(answer) = table.answer.clone() else {
            return BTreeSet::new();
        };
        answer
            .backends
            .iter()
            .flat_map(|backend| table.routable(backend))
            .collect()
    }
}

impl Shared {
    /// The live charts the admin socket answers, of what the last pull still has.
    #[cfg(unix)]
    pub(crate) fn speeds(&self) -> serde_json::Value {
        let answer = self.current();
        if let Some(answer) = &answer {
            self.charts.keep(answer);
        }
        self.charts.frame(answer.as_deref())
    }

    /// The routing synopsis the admin socket answers (ARCHITECTURE.md, "The
    /// routing synopsis for the web UI"), built under one table lock from the
    /// last pull and the last probes; `Err("not-ready")` before the source's
    /// first answer.
    #[cfg(unix)]
    pub(crate) fn synopsis(&self) -> Result<serde_json::Value, &'static str> {
        use serde_json::json;
        let table = self.lock();
        let answer = table.answer.clone().ok_or("not-ready")?;
        let mut endpoints: Vec<&str> = router::RELAY_ROUTES.to_vec();
        endpoints.push(router::MODELS_ROUTE);
        let available: BTreeSet<String> = answer
            .backends
            .iter()
            .flat_map(|backend| table.routable(backend))
            .collect();
        let backends: Vec<serde_json::Value> = answer
            .backends
            .iter()
            .map(|backend| {
                let routable = table.routable(backend);
                let class = match table.health.get(&backend.name) {
                    Some(health)
                        if backend.state == BackendState::Running
                            && health.address == backend.address =>
                    {
                        health.class()
                    }
                    _ => probe::Class::Unknown,
                };
                let engine = pai_core::gateway_cfg::row_of(&backend.name).map(|(engine, _)| engine);
                let models: Vec<serde_json::Value> = backend
                    .models
                    .iter()
                    .map(|model| {
                        let routed = routable.contains(&model.name);
                        let paths =
                            engine
                                .zip(model.usage.as_deref())
                                .and_then(|(engine, usage)| {
                                    pai_core::gateway_cfg::endpoints(engine, usage)
                                });
                        let mut row = json!({"name": model.name, "listed": routed,
                                             "routed": routed, "endpoints": paths});
                        if let Some(config) = &model.config {
                            row["config"] = json!(config);
                        }
                        row
                    })
                    .collect();
                json!({
                    "name": backend.name,
                    "state": backend.state.word(),
                    "health": class.word(),
                    "startable": backend.startable,
                    "models": models,
                })
            })
            .collect();
        Ok(json!({
            "paths": [{"path": router::API_PATH, "endpoints": endpoints}],
            "available": available,
            "backends": backends,
        }))
    }
}

impl Table {
    /// Counts one more held request of `want`; whether its profile is newly wanted.
    fn want(&mut self, want: &(String, Option<String>)) -> bool {
        let new = !self.wants.keys().any(|(profile, _)| *profile == want.0);
        *self.wants.entry(want.clone()).or_default() += 1;
        new
    }

    /// One held request of `want` less; whether its profile is no longer wanted.
    fn unwant(&mut self, want: &(String, Option<String>)) -> bool {
        if let Some(count) = self.wants.get_mut(want) {
            *count -= 1;
            if *count == 0 {
                self.wants.remove(want);
            }
        }
        !self.wants.keys().any(|(profile, _)| *profile == want.0)
    }

    /// Whether a running backend's last answer at its address was an empty Strata
    /// listing.
    fn answers_empty(&self, backend: &Backend) -> bool {
        backend.state == BackendState::Running
            && self
                .health
                .get(&backend.name)
                .is_some_and(|health| health.address == backend.address && health.answers_empty())
    }

    /// The names a backend serves now: the names its last good answer lists that
    /// the source names for it too, when it is running and up at its address.
    fn routable(&self, backend: &Backend) -> BTreeSet<String> {
        let Some(health) = self.health.get(&backend.name) else {
            return BTreeSet::new();
        };
        if health.address != backend.address || backend.state != BackendState::Running {
            return BTreeSet::new();
        }
        let Some(listed) = health.listed() else {
            return BTreeSet::new();
        };
        backend
            .models
            .iter()
            .filter(|model| listed.contains_key(&model.name))
            .map(|model| model.name.clone())
            .collect()
    }
}
