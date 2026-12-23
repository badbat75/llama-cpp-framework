//! The live traffic (ARCHITECTURE.md, "The live traffic of each path"): the requests
//! under way per path, model, backend and phase, with the tries sent and the first
//! bytes answered since the gateway's start. A request's line owns a [`Flow`], so
//! every way out takes its count away. Its mutex is its own, never taken with the
//! table's lock held, and a frame is built only for a watcher.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::{router, Shared};

#[derive(Clone, Copy)]
pub(crate) enum Phase {
    Queued,
    Receiving,
    Held,
    Reading,
    Working,
    Answering,
}

type Key = (&'static str, Option<String>, Option<String>);

#[derive(Default)]
struct Row {
    /// The requests in each phase, in `Phase`'s order.
    now: [u64; 6],
    sent: u64,
    answered: u64,
}

#[derive(Default)]
pub(crate) struct Traffic {
    rows: Mutex<BTreeMap<Key, Row>>,
    /// Told at each change.
    changed: tokio::sync::watch::Sender<()>,
    /// The frames built.
    pub built: AtomicU64,
}

impl Traffic {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<Key, Row>> {
        self.rows.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One good answer of `GET /v1/models`, which has no phase.
    pub fn listed(&self) {
        let mut rows = self.lock();
        let row = rows.entry((router::MODELS_ROUTE, None, None)).or_default();
        row.sent += 1;
        row.answered += 1;
        drop(rows);
        self.changed.send_replace(());
    }

    #[cfg(unix)]
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<()> {
        self.changed.subscribe()
    }

    /// The whole snapshot.
    #[cfg(unix)]
    pub fn frame(&self) -> serde_json::Value {
        use serde_json::json;
        self.built.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let rows: Vec<serde_json::Value> = self
            .lock()
            .iter()
            .map(|((path, model, backend), row)| {
                let [queued, receiving, held, reading, working, answering] = row.now;
                json!({
                    "path": path, "model": model, "backend": backend,
                    "queued": queued, "receiving": receiving, "held": held,
                    "reading": reading, "working": working, "answering": answering,
                    "sent": row.sent, "answered": row.answered,
                })
            })
            .collect();
        json!({ "traffic": rows })
    }
}

/// Where one request is counted. A request of no relay route is never counted.
pub(crate) struct Flow {
    shared: Arc<Shared>,
    path: Option<&'static str>,
    at: Option<(Key, Phase)>,
}

impl Flow {
    pub fn new(shared: &Arc<Shared>, path: &str) -> Flow {
        Flow {
            shared: shared.clone(),
            path: router::RELAY_ROUTES.iter().copied().find(|r| *r == path),
            at: None,
        }
    }

    /// Moves the request to `phase` on the row of `model` and `backend`.
    pub fn to(&mut self, phase: Phase, model: Option<&str>, backend: Option<&str>) {
        self.enter(phase, model, backend, 0);
    }

    /// As `to`, for one try sent to a backend.
    pub fn sent(&mut self, phase: Phase, model: Option<&str>, backend: &str) {
        self.enter(phase, model, Some(backend), 1);
    }

    fn enter(&mut self, phase: Phase, model: Option<&str>, backend: Option<&str>, sent: u64) {
        if let Some(path) = self.path {
            let key = (path, model.map(str::to_string), backend.map(str::to_string));
            self.shift(Some((key, phase)), sent, 0);
        }
    }

    /// The answer's first byte.
    pub fn answering(&mut self) {
        if let Some((key, _)) = self.at.clone() {
            self.shift(Some((key, Phase::Answering)), 0, 1);
        }
    }

    /// Takes the count from where it is to `next` in one step.
    fn shift(&mut self, next: Option<(Key, Phase)>, sent: u64, answered: u64) {
        let traffic = &self.shared.traffic;
        let mut rows = traffic.lock();
        if let Some((key, phase)) = self.at.take() {
            if let Some(row) = rows.get_mut(&key) {
                row.now[phase as usize] -= 1;
            }
        }
        if let Some((key, phase)) = &next {
            let row = rows.entry(key.clone()).or_default();
            row.now[*phase as usize] += 1;
            row.sent += sent;
            row.answered += answered;
        }
        drop(rows);
        self.at = next;
        traffic.changed.send_replace(());
    }
}

impl Drop for Flow {
    fn drop(&mut self) {
        if self.at.is_some() {
            self.shift(None, 0, 0);
        }
    }
}
