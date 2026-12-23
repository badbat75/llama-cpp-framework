//! The gateway's side of `EngineSync` (ARCHITECTURE.md "Switching engines", "In the
//! gateway"): what it reports, and the backends it admits no new request to. It all
//! lives in the table, under the lock `choose` counts in, so a reported epoch proves
//! no request reached a closed backend after the count.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pai_core::client::ClientError;
use pai_core::gateway_cfg::{SwitchKey, SWITCH_KEYS};
use serde_json::{json, Value};

use crate::{hold, log, Limits, Shared};

/// The pace while something is closed or wanted.
const CLOSED_PACE: Duration = Duration::from_secs(1);

/// The highest `SwitchIdle`.
fn idle_most() -> u64 {
    SWITCH_KEYS
        .iter()
        .find(|key| key.member == "switchIdle")
        .map_or(u64::MAX, |key| u64::from(key.highest))
}

/// What rules a held request now.
#[derive(Clone, Copy)]
pub(crate) struct Figures {
    pub close: Duration,
    pub wait: Duration,
    pub held: usize,
    /// Seconds.
    pub retry_after: u64,
}

/// The members of an answer's `hold`: `None` leaves the gateway's own.
#[derive(Default, Clone, Copy)]
struct Given {
    close: Option<u32>,
    wait: Option<u32>,
    held: Option<u32>,
    retry_after: Option<u32>,
}

impl Given {
    /// Each member is judged alone, by its setting's bounds.
    fn parse(hold: &Value) -> Given {
        let [_, _, _, close, _, _, wait, held, retry_after] = SWITCH_KEYS;
        let read = |name: &str, key: SwitchKey| {
            let value = i64::try_from(hold[name].as_u64()?).ok()?;
            key.judge(value).ok()
        };
        Given {
            close: read("close", close),
            wait: read("wait", wait),
            held: read("held", held),
            retry_after: read("retry_after", retry_after),
        }
    }
}

#[derive(Default)]
pub(crate) struct Gate {
    closed: BTreeSet<String>,
    /// The backends that left `closed`, each with the pulls started by then: only a
    /// later pull's rows admit it again.
    reopening: BTreeMap<String, u64>,
    epoch: u64,
    /// The last good answer, or the first try after none.
    since: Option<Instant>,
    /// The last try.
    tried: Option<Instant>,
    failing: bool,
    /// The good answers taken.
    answers: u64,
    /// The last good answer's refusals: each profile with its key and `Retry-After`.
    refused: BTreeMap<String, (String, u64)>,
    /// The last good answer's `hold`.
    hold: Given,
}

impl Gate {
    /// The figures of the moment: the last good answer's, else those of `limits`.
    pub(crate) fn figures(&self, limits: &Limits) -> Figures {
        let secs = |value: u32| Duration::from_secs(value.into());
        Figures {
            close: self.hold.close.map_or(limits.close_grace, secs),
            wait: self.hold.wait.map_or(limits.hold, secs),
            held: self.hold.held.map_or(limits.held, |held| held as usize),
            retry_after: self.hold.retry_after.map_or(hold::RETRY, u64::from),
        }
    }

    /// Whether `name` gets no new request.
    pub(crate) fn blocks(&self, name: &str) -> bool {
        self.closed.contains(name) || self.reopening.contains_key(name)
    }

    pub(crate) fn since(&self) -> Option<Instant> {
        self.since
    }

    pub(crate) fn answers(&self) -> u64 {
        self.answers
    }

    /// Whether the manager has not answered for `bound`.
    pub(crate) fn silent(&self, now: Instant, bound: Duration) -> bool {
        let now = self.tried.map_or(now, |tried| tried.max(now));
        self.since
            .is_some_and(|since| now.saturating_duration_since(since) >= bound)
    }

    /// The refusal of `profile` by an answer that came after the first `seen`.
    pub(crate) fn refusal(&self, profile: &str, seen: u64) -> Option<(String, u64)> {
        self.refused
            .get(profile)
            .filter(|_| self.answers > seen)
            .cloned()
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
        self.tried = Some(now);
        self.failing = false;
        self.answers += 1;
        self.refused = answer.refused;
        self.hold = answer.hold;
        reopens
    }

    /// Takes a call with no good answer; whether it is the first of its run.
    fn failed(&mut self, now: Instant, bound: Duration) -> bool {
        self.since.get_or_insert(now);
        self.tried = Some(now);
        if self.silent(now, bound) {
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
    ready: Vec<String>,
    refused: BTreeMap<String, (String, u64)>,
    hold: Given,
}

impl Answered {
    fn parse(text: &str) -> Option<Answered> {
        let value: Value = serde_json::from_str(text).ok()?;
        let mut ready = Vec::new();
        let mut refused = BTreeMap::new();
        for verdict in value.get("verdicts")?.as_array()? {
            let Some(profile) = verdict["profile"].as_str() else {
                continue;
            };
            match verdict["verdict"].as_str() {
                Some("ready") => ready.push(profile.to_string()),
                Some("refused") => {
                    let key = verdict["key"].as_str().unwrap_or_default();
                    let retry = verdict["retry_after"].as_u64().unwrap_or(hold::RETRY);
                    refused.insert(profile.to_string(), (key.to_string(), retry));
                }
                _ => {}
            }
        }
        Some(Answered {
            ready,
            refused,
            hold: Given::parse(&value["hold"]),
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
    pub(crate) fn sync_report(&self, now: Instant) -> String {
        let table = self.lock();
        let in_flight: BTreeMap<&String, usize> = table
            .load
            .iter()
            .map(|(name, load)| (name, load.in_flight()))
            .filter(|(_, count)| *count > 0)
            .collect();
        // No age past the longest idle time that can be set says more.
        let most = idle_most();
        let idle: BTreeMap<&String, u64> = table
            .load
            .iter()
            .filter_map(|(name, load)| Some((name, load.idle_secs(now)?.min(most))))
            .collect();
        json!({
            "session": self.session,
            "epoch": table.gate.epoch,
            "wanted": table
                .wants
                .keys()
                .map(|(profile, key_id)| json!({"profile": profile, "key_id": key_id}))
                .collect::<Vec<_>>(),
            "in_flight": in_flight,
            "queued": self.waiting.load(Ordering::SeqCst),
            "idle": idle,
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
                // Ready with rows that do not serve it yet: they are old.
                let stale = answer
                    .ready
                    .iter()
                    .any(|profile| !table.serves_now(profile));
                let reopens = table.gate.answered(answer, pulls, now);
                drop(table);
                self.changed.send_replace(());
                if reopens || stale {
                    self.pull_asked.notify_one();
                }
            }
            Err(note) => {
                let first = table.gate.failed(now, self.limits.manager_silence);
                drop(table);
                self.changed.send_replace(());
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

    /// The wait before the next sync, `most` with nothing closed or wanted.
    pub(crate) fn sync_pace(&self, most: Duration) -> Duration {
        let table = self.lock();
        if table.gate.closed.is_empty() && table.wants.is_empty() {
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
