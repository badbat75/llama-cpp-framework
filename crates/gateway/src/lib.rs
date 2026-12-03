//! pai-gateway's library (ARCHITECTURE.md, "The gateway (R11", GW3a): the pull of
//! the source's answer and the last good one, the key check, the probes of the
//! backends and `GET /v1/models`.

mod auth;
mod client;
mod log;
pub mod manager;
mod probe;
mod router;
pub mod run;
mod state;

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pai_core::client::{ClientError, GatewayConfig};

use probe::{Health, Outcome};
use state::{Answer, Backend, BackendState};

/// The bound one probe of a backend may take, as the design gives it.
const DEFAULT_PROBE_BOUND: Duration = Duration::from_secs(2);

/// Where the gateway reads its configuration: the manager's `GatewayConfig`
/// (GW3b wires the real client).
pub trait Source: Send + Sync {
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError>;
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
    table: Mutex<Table>,
    /// The note of the last failed pull, logged when it changes.
    source_note: Mutex<Option<&'static str>>,
}

/// The answer and the health of its backends, under one lock: a pull replaces the
/// answer and forgets the health it no longer keeps in the same step.
#[derive(Default)]
struct Table {
    answer: Option<Arc<Answer>>,
    health: HashMap<String, Health>,
    next_generation: u64,
}

impl Gateway {
    /// A gateway with no answer yet, and the probe bound of the design.
    pub fn new(log: Arc<dyn LogSink>) -> Gateway {
        Gateway {
            probe_bound: DEFAULT_PROBE_BOUND,
            shared: Arc::new(Shared {
                log,
                table: Mutex::new(Table::default()),
                source_note: Mutex::new(None),
            }),
        }
    }

    /// The bound one probe of a backend may take.
    pub fn with_probe_bound(mut self, bound: Duration) -> Gateway {
        self.probe_bound = bound;
        self
    }

    /// One pull of the source: a good answer replaces the last, a bad one or a
    /// failed call keeps it.
    pub fn pull(&self, source: &dyn Source) {
        self.apply(source.gateway_config());
    }

    /// Applies one pull's result: a good answer replaces the last; a failed call or
    /// a bad answer keeps it, and is noted.
    pub(crate) fn apply(&self, result: Result<GatewayConfig, ClientError>) {
        match result {
            Err(ClientError::NotAuthorized) => self.shared.source_failed("refused"),
            Err(_) => self.shared.source_failed("no reply"),
            Ok(config) => match Answer::from_config(&config) {
                None => self.shared.source_failed("bad answer"),
                Some(answer) => self.shared.install(answer),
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
                let outcome = probe::probe_once(address, bound).await;
                shared.finish_probe(&name, address, generation, outcome);
            });
        }
        while probes.join_next().await.is_some() {}
    }

    /// The HTTP router: the key check and `GET /v1/models`.
    pub fn router(&self) -> axum::Router {
        router::router(self.shared.clone())
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn current(&self) -> Option<Arc<Answer>> {
        self.lock().answer.clone()
    }

    /// Stores `answer` under the health lock, and forgets the health of every row
    /// it no longer has as running at the same address. Nothing is logged here: a
    /// row that stopped or moved is not a backend gone down.
    fn install(&self, answer: Answer) {
        let mut table = self.lock();
        table.health.retain(|name, health| {
            answer.backends.iter().any(|backend| {
                backend.name == *name
                    && backend.address == health.address
                    && backend.state == BackendState::Running
            })
        });
        table.answer = Some(Arc::new(answer));
        drop(table);
        *self.source_note.lock().unwrap_or_else(|e| e.into_inner()) = None;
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

impl Table {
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
            .filter(|model| listed.contains(&model.name))
            .map(|model| model.name.clone())
            .collect()
    }
}
