//! Tokens per second (ARCHITECTURE.md, "The live traffic of each path", 2b): the
//! engines' counters, read while somebody watches and this gateway has a request
//! under way at a model, and the arithmetic over them. Only numbers are kept of
//! an answer: llama.cpp's slots may hold prompt and answer text.

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::MissedTickBehavior;

use crate::metrics::Timings;
use crate::{client, Shared};

/// The period of the readings.
pub(crate) const EVERY: Duration = Duration::from_secs(2);

/// The time one reading may take, and the longest answer read.
const READ_BOUND: Duration = Duration::from_secs(1);
const READ_BYTES: usize = 1024 * 1024;

/// The span a rate is taken over: the answer's, and the prompt's, which grows a
/// batch at a time. A shorter span than the least is no figure.
const ANSWER_WINDOW: Duration = Duration::from_secs(4);
const PROMPT_WINDOW: Duration = Duration::from_secs(10);
const LEAST_SPAN: Duration = Duration::from_secs(1);

/// The reading rate and the answering rate, tokens per second.
pub(crate) type Rates = (Option<f64>, Option<f64>);

/// One request the engine serves, with its counters.
struct Request {
    /// Which request it is: the slot, and its task (llama.cpp) or its prompt's
    /// length (Strata). Two prompts of equal length, one after the other on one
    /// Strata slot, are not told apart.
    id: (u64, i64),
    read: Option<u64>,
    written: Option<u64>,
}

/// What one reading of an engine's counters shows.
pub(crate) struct Reading(Vec<Request>);

#[derive(Deserialize)]
struct LlamaSlot {
    id: Option<u64>,
    is_processing: bool,
    id_task: Option<i64>,
    n_prompt_tokens_processed: Option<u64>,
    #[serde(default)]
    next_token: Vec<NextToken>,
}

#[derive(Deserialize)]
struct NextToken {
    n_decoded: Option<u64>,
}

#[derive(Deserialize)]
struct StrataMetrics {
    live: StrataLive,
}

#[derive(Deserialize)]
struct StrataLive {
    #[serde(default)]
    slots: Vec<StrataSlot>,
    state: Option<String>,
    prompt_tokens: Option<i64>,
    prompt_read: Option<u64>,
    generated: Option<u64>,
}

#[derive(Deserialize)]
struct StrataSlot {
    slot: u64,
    state: String,
    prompt_tokens: Option<i64>,
    prompt_read: Option<u64>,
    generated: Option<u64>,
}

impl Reading {
    /// The body of llama.cpp's `GET /slots`; `None` for another shape.
    pub fn llama(body: &[u8]) -> Option<Reading> {
        let slots: Vec<LlamaSlot> = serde_json::from_slice(body).ok()?;
        slots
            .into_iter()
            .filter(|slot| slot.is_processing)
            .map(|slot| {
                Some(Request {
                    id: (slot.id.unwrap_or(0), slot.id_task?),
                    read: slot.n_prompt_tokens_processed,
                    written: slot.next_token.first().and_then(|next| next.n_decoded),
                })
            })
            .collect::<Option<_>>()
            .map(Reading)
    }

    /// The body of Strata's `GET /metrics`; `None` for another shape.
    pub fn strata(body: &[u8]) -> Option<Reading> {
        let live = serde_json::from_slice::<StrataMetrics>(body).ok()?.live;
        let mut requests: Vec<Request> = live
            .slots
            .iter()
            .filter(|slot| slot.state != "idle")
            .map(|slot| Request {
                id: (slot.slot, slot.prompt_tokens.unwrap_or(0)),
                read: slot.prompt_read,
                written: slot.generated,
            })
            .collect();
        // With no slot serving, the request is in `live` itself.
        if requests.is_empty() && live.state.as_deref() != Some("idle") {
            requests.push(Request {
                id: (u64::MAX, live.prompt_tokens.unwrap_or(0)),
                read: live.prompt_read,
                written: live.generated,
            });
        }
        Some(Reading(requests))
    }
}

/// The readings of one model at one backend.
#[derive(Default)]
pub(crate) struct Meter(VecDeque<(Instant, Reading)>);

impl Meter {
    /// Takes the reading made at `at` (`None`: it failed) and gives the
    /// reading rate and the answering rate, tokens per second.
    pub fn add(&mut self, at: Instant, reading: Option<Reading>) -> Rates {
        let Some(reading) = reading else {
            return (None, None);
        };
        self.0.push_back((at, reading));
        while self
            .0
            .front()
            .is_some_and(|(then, _)| at.duration_since(*then) > PROMPT_WINDOW)
        {
            self.0.pop_front();
        }
        (
            self.rate(PROMPT_WINDOW, |request| request.read),
            self.rate(ANSWER_WINDOW, |request| request.written),
        )
    }

    /// The sum, over the requests of the newest reading, of each one's growth
    /// since the oldest reading in `window` that shows the same request with its
    /// counter not gone back since.
    fn rate(&self, window: Duration, counter: fn(&Request) -> Option<u64>) -> Option<f64> {
        let (now, newest) = self.0.back()?;
        let mut sum = 0.0;
        for request in &newest.0 {
            let Some(last) = counter(request) else {
                continue;
            };
            let mut first = (last, Duration::ZERO);
            for (then, reading) in self.0.iter().rev().skip(1) {
                let age = now.duration_since(*then);
                let count = reading
                    .0
                    .iter()
                    .find(|r| r.id == request.id)
                    .and_then(counter);
                match count {
                    Some(count) if age <= window && count <= first.0 => first = (count, age),
                    _ => break,
                }
            }
            if first.1 >= LEAST_SPAN {
                sum += (last - first.0) as f64 / first.1.as_secs_f64();
            }
        }
        (sum > 0.0).then_some(sum)
    }
}

/// The reading rate and the answering rate of one finished answer.
pub(crate) fn last(timings: &Timings) -> Rates {
    let rate = |tokens: Option<u64>, ms: Option<f64>| match (tokens, ms) {
        (Some(tokens), Some(ms)) if tokens >= 2 && ms > 0.0 => Some(tokens as f64 * 1000.0 / ms),
        _ => None,
    };
    (
        rate(timings.prompt_n, timings.prompt_ms),
        rate(timings.predicted_n, timings.predicted_ms),
    )
}

/// Reads, each `every`, the engines of the models that serve a request while the
/// traffic is watched: one task per backend, and none while its last is running.
pub(crate) async fn watch_engines(shared: Arc<Shared>, every: Duration) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut reads = JoinSet::new();
    let mut busy: BTreeMap<String, AbortHandle> = BTreeMap::new();
    loop {
        ticks.tick().await;
        while reads.try_join_next().is_some() {}
        busy.retain(|_, read| !read.is_finished());
        if !shared.traffic.watched() {
            shared.traffic.forget_live(|_| false);
            continue;
        }
        let Some(answer) = shared.current() else {
            shared.traffic.forget_live(|_| false);
            continue;
        };
        // A backend that left the answer is read no more: no frozen figure.
        shared
            .traffic
            .forget_live(|backend| answer.backends.iter().any(|row| row.name == backend));
        for (backend, models) in shared.traffic.serving() {
            let row = answer.backends.iter().find(|row| row.name == backend);
            let Some(address) = row.map(|row| row.address) else {
                continue;
            };
            busy.entry(backend.clone()).or_insert_with(|| {
                reads.spawn(read_engine(shared.clone(), backend, address, models))
            });
        }
    }
}

/// One reading of one backend for each of `models`. The gateway holds no
/// credential of an engine, so one that asks for a key gives no figure.
async fn read_engine(
    shared: Arc<Shared>,
    backend: String,
    address: SocketAddr,
    models: Vec<String>,
) {
    if backend.starts_with(pai_core::gateway_cfg::STRATA_ROW_PREFIX) {
        // One answer for the engine, whatever the name.
        let body = get(address, "/metrics").await;
        let at = Instant::now();
        for model in &models {
            let reading = body.as_deref().and_then(Reading::strata);
            shared.traffic.read(&backend, model, at, reading);
        }
    } else {
        for model in &models {
            let name = pai_core::hf::percent_encode(model);
            let path = format!("/slots?model={name}&autoload=false");
            let body = get(address, &path).await;
            let reading = body.as_deref().and_then(Reading::llama);
            shared
                .traffic
                .read(&backend, model, Instant::now(), reading);
        }
    }
}

/// The body of a good answer within the bounds; never logged.
async fn get(address: SocketAddr, path: &str) -> Option<Vec<u8>> {
    let answer = tokio::time::timeout(READ_BOUND, client::get(address, path, READ_BYTES)).await;
    match answer {
        Ok(Ok((200, body))) => Some(body),
        _ => None,
    }
}
