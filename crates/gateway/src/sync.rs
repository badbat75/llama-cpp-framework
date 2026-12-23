//! The gateway's side of `EngineSync` (ARCHITECTURE.md "Switching engines", "In the
//! gateway"): what it reports, and the backends it admits no new request to. It all
//! lives in the table, under the lock `choose` counts in, so a reported epoch proves
//! no request reached a closed backend after the count.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pai_core::client::ClientError;
use serde_json::{json, Value};

use crate::{log, Shared};

/// With no good answer for this long, nothing stays closed.
const STALE: Duration = Duration::from_secs(15);
/// The pace while something is closed.
const CLOSED_PACE: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(crate) struct Gate {
    closed: BTreeSet<String>,
    /// The backends that left `closed`, each with the pulls started by then: only a
    /// later pull's rows admit it again.
    reopening: BTreeMap<String, u64>,
    epoch: u64,
    /// The last good answer, or the first try after none.
    since: Option<Instant>,
    failing: bool,
}

impl Gate {
    /// Whether `name` gets no new request.
    pub(crate) fn blocks(&self, name: &str) -> bool {
        self.closed.contains(name) || self.reopening.contains_key(name)
    }

    /// The pull `seq` has been applied: its rows are newer than what reopened before it.
    pub(crate) fn pulled(&mut self, seq: u64) {
        self.reopening.retain(|_, barrier| seq <= *barrier);
    }

    /// Takes a good answer; whether a backend started to reopen.
    fn answered(&mut self, answer: Answered, pulls: u64, now: Instant) -> bool {
        let left: Vec<String> = self.closed.difference(&answer.closed).cloned().collect();
        let reopens = !left.is_empty();
        self.reopening
            .extend(left.into_iter().map(|name| (name, pulls)));
        self.reopening
            .retain(|name, _| !answer.closed.contains(name));
        self.closed = answer.closed;
        self.epoch = answer.epoch;
        self.since = Some(now);
        self.failing = false;
        reopens
    }

    /// Takes a call with no good answer; whether it is the first of its run.
    fn failed(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(*self.since.get_or_insert(now)) >= STALE {
            self.closed.clear();
            self.reopening.clear();
        }
        !std::mem::replace(&mut self.failing, true)
    }
}

/// What an answer says that the gateway obeys today.
struct Answered {
    epoch: u64,
    closed: BTreeSet<String>,
}

impl Answered {
    fn parse(text: &str) -> Option<Answered> {
        let value: Value = serde_json::from_str(text).ok()?;
        value.get("verdicts")?.as_array()?;
        Some(Answered {
            epoch: value.get("epoch")?.as_u64()?,
            closed: value
                .get("closed")?
                .as_array()?
                .iter()
                .map(|name| name.as_str().map(str::to_string))
                .collect::<Option<_>>()?,
        })
    }
}

impl Shared {
    pub(crate) fn sync_report(&self) -> String {
        let table = self.lock();
        let in_flight: BTreeMap<&String, usize> = table
            .load
            .iter()
            .map(|(name, load)| (name, load.in_flight()))
            .filter(|(_, count)| *count > 0)
            .collect();
        json!({
            "session": self.session,
            "epoch": table.gate.epoch,
            "wanted": [],
            "in_flight": in_flight,
            "queued": self.waiting.load(Ordering::SeqCst),
        })
        .to_string()
    }

    pub(crate) fn apply_sync(&self, result: Result<String, ClientError>, now: Instant) {
        let answer = match result {
            Ok(text) => Answered::parse(&text).ok_or("bad answer"),
            Err(ClientError::NotAuthorized) => Err("refused"),
            Err(_) => Err("no reply"),
        };
        let mut table = self.lock();
        match answer {
            Ok(answer) => {
                let pulls = self.pulls.load(Ordering::SeqCst);
                let reopens = table.gate.answered(answer, pulls, now);
                drop(table);
                if reopens {
                    self.pull_asked.notify_one();
                }
            }
            Err(note) => {
                let first = table.gate.failed(now);
                drop(table);
                if first {
                    self.log.line(&log::engine_sync(note));
                }
            }
        }
    }

    /// The epoch of the last good answer.
    pub(crate) fn epoch(&self) -> u64 {
        self.lock().gate.epoch
    }

    /// The wait for the next sync, `most` with nothing closed.
    pub(crate) fn sync_wait(&self, most: Duration) -> Duration {
        if self.lock().gate.closed.is_empty() {
            most
        } else {
            most.min(CLOSED_PACE)
        }
    }

    /// Whether a backend waits for a pull newer than `seq`.
    pub(crate) fn awaits_pull_after(&self, seq: u64) -> bool {
        self.lock()
            .gate
            .reopening
            .values()
            .any(|barrier| *barrier >= seq)
    }
}
