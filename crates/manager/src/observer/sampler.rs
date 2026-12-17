//! M2: the observer's 1 s sampler and its `Live` answer (ARCHITECTURE.md
//! "Always running, and the node's metrics").

use pai_core::node_sample::{sample, series_values, CpuTimes, History, Sample};
use serde_json::{json, Value};
use std::path::Path;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// The read a step takes, a seam a test blocks or panics in.
pub type Reader = Box<dyn Fn(&Path, &mut Option<CpuTimes>) -> Sample + Send + Sync>;

/// The sampling period, in seconds (ARCHITECTURE.md, "The sampling").
const PERIOD: Duration = Duration::from_secs(1);

/// The deadline after `prev` once `now` is known (the loop's clamp): one
/// period past `prev` while the step is not a whole period late, one period
/// past `now` once it is, so a long stall is not caught up in a burst.
pub fn next_deadline(prev: Instant, now: Instant) -> Instant {
    if now.saturating_duration_since(prev) < PERIOD {
        prev + PERIOD
    } else {
        now + PERIOD
    }
}

struct State {
    newest: Option<(u64, Sample)>,
    /// The wall second of the last step (0 for a stamp before the epoch).
    wall: Option<u64>,
    history: History,
}

/// The newest sample and the in-memory history, over a root (`/` in production).
pub struct Sampler {
    root: PathBuf,
    state: Mutex<State>,
    /// The previous CPU times, apart from the shared state: the stepping
    /// thread holds this mutex through its read, so `live()` and
    /// `with_history()` never wait on one.
    cpu: Mutex<Option<CpuTimes>>,
    reader: Reader,
}

/// The mutex after a panic inside it: the data stands as it was, so one panic
/// breaks neither sampling nor `Live` (M2c).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Sampler {
    /// A sampler over the root, reading with M1's `sample`.
    pub fn new(root: PathBuf) -> Self {
        let reader: Reader = Box::new(sample);
        Self::with_reader(root, reader)
    }

    /// A sampler over the root, reading with `reader`.
    pub fn with_reader(root: PathBuf, reader: Reader) -> Self {
        Sampler {
            root,
            state: Mutex::new(State {
                newest: None,
                wall: None,
                history: History::new(),
            }),
            cpu: Mutex::new(None),
            reader,
        }
    }

    /// One step under the sampling loop's guard (M2d): a panic inside the
    /// step is caught here, printed once on stderr and answered false, so the
    /// loop goes on; the `cpu` mutex the step held stays poisoned and is
    /// recovered at the next step, as `step` documents.
    pub fn step_guarded(&self, wall: SystemTime) -> bool {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.step(wall))) {
            Ok(()) => true,
            Err(_) => {
                eprintln!("{}", crate::strings::t("observer-sample-panicked"));
                false
            }
        }
    }

    /// One step: the read under the root, kept as the newest with `time` the
    /// wall stamp in whole seconds, and the sample's series folded into the
    /// history, the previous CPU times carried between the steps so the second
    /// step carries a CPU figure. The read runs under the `cpu` mutex alone:
    /// no lock of the shared state is held while it runs, so `live()` and
    /// `with_history()` answer meanwhile, and a read that panics poisons the
    /// `cpu` mutex alone, recovered at the next step, leaving `Live` and the
    /// history as they were. A stamp before the epoch has no seconds
    /// since the epoch: the sample is still the newest (at `time` 0) and the
    /// history is not folded (ARCHITECTURE.md, "The clock": the latest wall
    /// clock wins, nothing stops).
    pub fn step(&self, wall: SystemTime) {
        let mut prev = lock(&self.cpu);
        let sample = (self.reader)(&self.root, &mut prev);
        drop(prev);
        let stamp = wall.duration_since(SystemTime::UNIX_EPOCH).ok();
        let mut state = lock(&self.state);
        if let Some(secs) = stamp {
            for (series, value) in series_values(&sample) {
                state.history.add(&series, secs.as_secs(), value);
            }
        }
        let secs = stamp.map_or(0, |d| d.as_secs());
        state.wall = Some(secs);
        state.newest = Some((secs, sample));
    }

    /// The wall second the history is keyed by: the last step's, or the
    /// current wall time before the first step (a fresh observer answers the
    /// history it loaded). The monotonic clock is no part of it.
    pub fn history_now(&self) -> u64 {
        lock(&self.state).wall.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        })
    }

    /// The `Live` answer's body: the newest sample in the wire shape, null
    /// before the first step, with `done` true (ARCHITECTURE.md, "The wire").
    pub fn live(&self) -> Value {
        let state = lock(&self.state);
        let sample = state
            .newest
            .as_ref()
            .map(|(time, sample)| live_sample(*time, sample));
        json!({ "sample": sample, "done": true })
    }

    /// Replaces the history by one restored from the store (M4,
    /// ARCHITECTURE.md "Across a restart"): the newest sample is left alone,
    /// so `Live` stays null until the first step, and the time the observer
    /// was down reads as gaps.
    pub fn restore(&self, history: History) {
        lock(&self.state).history = history;
    }

    /// Reads the history under the lock.
    pub fn with_history<R>(&self, f: impl FnOnce(&History) -> R) -> R {
        f(&lock(&self.state).history)
    }
}

/// One sample in the wire shape: `time` the wall seconds since the epoch,
/// the cards in M1's bus order, and each source its figures or its reason
/// key (ARCHITECTURE.md, "The wire").
fn live_sample(time: u64, sample: &Sample) -> Value {
    let gpus: Vec<Value> = sample
        .gpus
        .iter()
        .map(|card| match &card.memory {
            Ok(memory) => json!({
                "pci": card.pci,
                "total_mib": memory.total_mib,
                "used_mib": memory.used_mib,
            }),
            Err(reason) => json!({ "pci": card.pci, "reason": reason }),
        })
        .collect();
    let ram = match sample.ram {
        Ok(ram) => json!({ "total_mib": ram.total_mib, "used_mib": ram.used_mib }),
        Err(reason) => json!({ "reason": reason }),
    };
    let cpu = match sample.cpu {
        Ok(permille) => json!({ "busy_permille": permille }),
        Err(reason) => json!({ "reason": reason }),
    };
    json!({ "time": time, "gpus": gpus, "ram": ram, "cpu": cpu })
}
