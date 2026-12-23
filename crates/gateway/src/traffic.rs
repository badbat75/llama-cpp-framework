//! The live traffic (ARCHITECTURE.md, "The live traffic of each path"): the requests
//! under way per path, model, backend and phase, with the tries sent and the first
//! bytes answered since the gateway's start. A request's line owns a [`Flow`], so
//! every way out takes its count away. Its mutex is its own, never taken with the
//! table's lock held, and a frame is built only for a watcher.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use crate::speed::{Counts, Meter, Rates, Reading, Sums};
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

/// The speeds and counts of one model at one backend.
#[derive(Default)]
struct Speeds {
    meter: Meter,
    live: Rates,
    last: Rates,
    counts: Counts,
    /// Grows when a request enters or leaves the model there.
    generation: u64,
}

/// The backend and model a request counted at `at` is sent to.
fn sent_to(at: &Option<(Key, Phase)>) -> Option<(String, String)> {
    let ((_, model, backend), phase) = at.as_ref()?;
    if (*phase as usize) < Phase::Reading as usize {
        return None;
    }
    Some((backend.clone()?, model.clone()?))
}

/// Whether a request of `model` is sent to `backend` and not over yet.
fn serves(rows: &BTreeMap<Key, Row>, backend: &str, model: &str) -> bool {
    rows.iter().any(|((_, m, b), row)| {
        m.as_deref() == Some(model)
            && b.as_deref() == Some(backend)
            && row.now[Phase::Reading as usize..].iter().any(|n| *n > 0)
    })
}

#[derive(Default)]
pub(crate) struct Traffic {
    rows: Mutex<BTreeMap<Key, Row>>,
    /// By backend and model. Taken after `rows` when both are.
    speeds: Mutex<BTreeMap<(String, String), Speeds>>,
    /// Told at each change.
    changed: tokio::sync::watch::Sender<()>,
    /// The frames built.
    pub built: AtomicU64,
}

impl Traffic {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<Key, Row>> {
        self.rows.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn speeds(&self) -> MutexGuard<'_, BTreeMap<(String, String), Speeds>> {
        self.speeds.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The models with a request under way, by backend.
    pub fn serving(&self) -> BTreeMap<String, Vec<String>> {
        let mut serving: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let rows = self.lock();
        for (_, model, backend) in rows.keys() {
            if let (Some(model), Some(backend)) = (model, backend) {
                let models = serving.entry(backend.clone()).or_default();
                if !models.contains(model) && serves(&rows, backend, model) {
                    models.push(model.clone());
                }
            }
        }
        serving.retain(|_, models| !models.is_empty());
        serving
    }

    /// Taken before a reading is asked for, for `read`.
    pub fn generation(&self, backend: &str, model: &str) -> u64 {
        self.speeds()
            .entry((backend.to_string(), model.to_string()))
            .or_default()
            .generation
    }

    /// The reading of `model` at `backend` made at `at`; dropped when the model
    /// has no request there any more. Its counts are dropped when a request
    /// entered or left since `generation`: they may be another's. Gives the
    /// reading's per request sums, for the live chart.
    pub fn read(
        &self,
        backend: &str,
        model: &str,
        generation: u64,
        at: Instant,
        reading: Option<Reading>,
    ) -> Sums {
        let rows = self.lock();
        if !serves(&rows, backend, model) {
            return (None, None);
        }
        let mut speeds = self.speeds();
        let entry = speeds
            .entry((backend.to_string(), model.to_string()))
            .or_default();
        let counts = reading
            .as_ref()
            .filter(|_| entry.generation == generation)
            .map(Reading::counts)
            .unwrap_or_default();
        let read = reading.is_some();
        let live = entry.meter.add(at, reading);
        // A failed reading shows nothing of this step.
        let sums = if read {
            entry.meter.per_request()
        } else {
            (None, None)
        };
        let changed = live != entry.live || counts != entry.counts;
        entry.live = live;
        entry.counts = counts;
        drop(speeds);
        drop(rows);
        if changed {
            self.changed.send_replace(());
        }
        sums
    }

    /// Drops the readings, the live figures and the counts of the backends not `read` now.
    pub fn forget_live(&self, read: impl Fn(&str) -> bool) {
        let mut changed = false;
        for ((backend, _), speeds) in self.speeds().iter_mut() {
            if !read(backend) {
                changed |= speeds.live != (None, None) || speeds.counts != Counts::default();
                speeds.meter = Meter::default();
                speeds.live = (None, None);
                speeds.counts = Counts::default();
            }
        }
        if changed {
            self.changed.send_replace(());
        }
    }

    /// Keeps the speeds of the last finished answer.
    pub fn finished(&self, backend: &str, model: &str, last: Rates) {
        if last == (None, None) {
            return;
        }
        self.speeds()
            .entry((backend.to_string(), model.to_string()))
            .or_default()
            .last = last;
        self.changed.send_replace(());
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
        let engines: Vec<serde_json::Value> = self
            .speeds()
            .iter()
            .filter(|(_, speeds)| {
                (speeds.live, speeds.last) != Default::default()
                    || speeds.counts != Counts::default()
            })
            .map(|((backend, model), speeds)| {
                json!({
                    "backend": backend, "model": model,
                    "readingRate": speeds.live.0, "answeringRate": speeds.live.1,
                    "lastReadingRate": speeds.last.0, "lastAnsweringRate": speeds.last.1,
                    "promptRead": speeds.counts.prompt_read,
                    "promptTotal": speeds.counts.prompt_total,
                    "written": speeds.counts.written,
                })
            })
            .collect();
        json!({ "traffic": rows, "engines": engines })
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
        let left = self.at.take();
        if let Some((key, phase)) = &left {
            if let Some(row) = rows.get_mut(key) {
                row.now[*phase as usize] -= 1;
            }
        }
        if let Some((key, phase)) = &next {
            let row = rows.entry(key.clone()).or_default();
            row.now[*phase as usize] += 1;
            row.sent += sent;
            row.answered += answered;
        }
        // The model's last request there is over: its live figures go at once.
        if let Some(((_, Some(model), Some(backend)), _)) = &left {
            if !serves(&rows, backend, model) {
                let at = (backend.clone(), model.clone());
                if let Some(speeds) = traffic.speeds().get_mut(&at) {
                    speeds.meter = Meter::default();
                    speeds.live = (None, None);
                }
            }
        }
        // A request entering or leaving a model there: the counts are another's.
        let (from, to) = (sent_to(&left), sent_to(&next));
        if from != to {
            let mut speeds = traffic.speeds();
            for at in [from, to].into_iter().flatten() {
                if let Some(speeds) = speeds.get_mut(&at) {
                    speeds.counts = Counts::default();
                    speeds.generation += 1;
                }
            }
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
