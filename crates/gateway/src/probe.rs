//! The health of the backends (ARCHITECTURE.md, "The table and health"): each
//! running backend's `GET /v1/models`, bounded in time and in size. A backend is
//! up at its first good answer, down at two failed probes or at once on a refused
//! connection. Its names are the rows its answer lists: those with source `preset`
//! (llama.cpp's router), and, for a Strata backend only (its row name starts with
//! `pai_core::gateway_cfg::STRATA_ROW_PREFIX`), those with no `source` key; a row
//! whose source is present and not `preset` is never listed. A Strata backend
//! whose listing has no row at all has lost its engine, which its next request
//! starts again: it is down at once, and `choose` may still send it that request.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::Duration;

use serde_json::Value;

use crate::client;

/// The path a backend lists its models at.
pub const LISTING_PATH: &str = "/v1/models";

/// The most bytes a probe's answer may carry.
pub const MAX_PROBE_BYTES: usize = 1024 * 1024;

/// Failed probes in a row that take an up backend down.
const FAILURES_TO_DOWN: u8 = 2;

/// How ready a model is at a backend, by the status word of its probe row: the
/// lower is chosen first (ARCHITECTURE.md, "Balancing").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// `loaded` or `sleeping`.
    Ready,
    Loading,
    Other,
}

impl Rank {
    fn of_row(row: &Value) -> Rank {
        match row["status"]["value"].as_str() {
            Some("loaded" | "sleeping") => Rank::Ready,
            Some("loading") => Rank::Loading,
            _ => Rank::Other,
        }
    }
}

/// What a backend's health says at present, as the log names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Unknown,
    Up,
    Down,
}

impl Class {
    /// The word the synopsis names the class by.
    #[cfg(unix)]
    pub(crate) fn word(self) -> &'static str {
        match self {
            Class::Unknown => "unknown",
            Class::Up => "up",
            Class::Down => "down",
        }
    }
}

/// What a backend's health says at present.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    /// Not probed yet, or probed and not answered: not routed to.
    Unknown,
    /// Up, with the names its last good answer listed.
    Up(BTreeMap<String, Rank>),
    Down,
    /// Down, but answering with an empty listing (Strata, its engine gone).
    Empty,
}

/// One backend's health, held at the address it was measured at, under the
/// generation it was made in: a probe lands only when the generation is still
/// its own.
#[derive(Debug, Clone)]
pub struct Health {
    pub address: SocketAddr,
    verdict: Verdict,
    failures: u8,
    /// A probe got a bad answer: not one that only ran out of time.
    bad: bool,
    generation: u64,
    /// Made since the last probe took it: a row new or reset is probed at once.
    fresh: bool,
}

/// One probe's result.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Listed(BTreeMap<String, Rank>),
    /// A Strata backend's listing with no row.
    Empty,
    /// An answer that is no listing, or a connection that failed.
    Failed,
    /// No answer within the probe's bound.
    TimedOut,
    Refused,
}

impl Health {
    /// The health of a backend first seen at `address`, unknown, under `generation`.
    pub fn new(address: SocketAddr, generation: u64) -> Health {
        Health {
            address,
            verdict: Verdict::Unknown,
            failures: 0,
            bad: false,
            generation,
            fresh: true,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether the row is new or reset and no probe has taken it yet; clears it.
    pub fn take_fresh(&mut self) -> bool {
        std::mem::replace(&mut self.fresh, false)
    }

    /// Whether the row is new or reset and no probe has taken it yet, without
    /// taking it.
    pub fn is_fresh(&self) -> bool {
        self.fresh
    }

    pub fn class(&self) -> Class {
        match self.verdict {
            Verdict::Unknown => Class::Unknown,
            Verdict::Up(_) => Class::Up,
            Verdict::Down | Verdict::Empty => Class::Down,
        }
    }

    /// Whether there is no verdict on the backend yet: no probe has answered,
    /// well or badly, and not two have run out of time.
    pub fn unprobed(&self) -> bool {
        self.verdict == Verdict::Unknown && !self.bad
    }

    /// Whether the backend's last answer was an empty Strata listing.
    pub fn answers_empty(&self) -> bool {
        self.verdict == Verdict::Empty
    }

    /// The names the backend lists, when it is up.
    pub fn listed(&self) -> Option<&BTreeMap<String, Rank>> {
        match &self.verdict {
            Verdict::Up(names) => Some(names),
            _ => None,
        }
    }

    /// Applies one probe's result. Returns `Some(up)` when the backend has just
    /// gone up or down, the transition a log line names; a probe that leaves the
    /// class as it was returns `None`.
    pub fn apply(&mut self, outcome: Outcome) -> Option<bool> {
        let before = self.class();
        match outcome {
            Outcome::Listed(names) => {
                self.verdict = Verdict::Up(names);
                self.failures = 0;
            }
            Outcome::Empty => {
                self.verdict = Verdict::Empty;
                self.failures = 0;
            }
            Outcome::Failed | Outcome::TimedOut => {
                self.bad |= outcome == Outcome::Failed;
                self.failures = self.failures.saturating_add(1);
                if self.failures >= FAILURES_TO_DOWN {
                    self.verdict = Verdict::Down;
                }
            }
            Outcome::Refused => {
                self.verdict = Verdict::Down;
                self.failures = FAILURES_TO_DOWN;
            }
        }
        let after = self.class();
        match after {
            Class::Up if after != before => Some(true),
            Class::Down if after != before => Some(false),
            _ => None,
        }
    }
}

/// One probe of the backend at `address`, given `bound` in all; `strata` says
/// whether the backend is a Strata one.
pub async fn probe_once(address: SocketAddr, bound: Duration, strata: bool) -> Outcome {
    match tokio::time::timeout(bound, client::get(address, LISTING_PATH, MAX_PROBE_BYTES)).await {
        Err(_) => Outcome::TimedOut,
        Ok(Err(client::Error::ConnectRefused)) => Outcome::Refused,
        Ok(Err(_)) => Outcome::Failed,
        Ok(Ok((200, body))) if strata && no_row(&body) => Outcome::Empty,
        Ok(Ok((200, body))) => listing(&body, strata).map_or(Outcome::Failed, Outcome::Listed),
        Ok(Ok(_)) => Outcome::Failed,
    }
}

/// The names of a listing's rows: a row whose source is `preset` is listed, a row
/// with no source only for a Strata backend (`strata`), and a row whose source is
/// present and not `preset` (null included) never. `None` when the body is no
/// listing.
fn listing(body: &[u8], strata: bool) -> Option<BTreeMap<String, Rank>> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let rows = value.get("data")?.as_array()?;
    Some(
        rows.iter()
            .filter(|row| match row.get("source") {
                None => strata,
                Some(source) => source == "preset",
            })
            .filter_map(|row| Some((row["id"].as_str()?.to_string(), Rank::of_row(row))))
            .collect(),
    )
}

/// Whether the body is a listing with no row at all.
fn no_row(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body)
        .is_ok_and(|value| value["data"].as_array().is_some_and(Vec::is_empty))
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
