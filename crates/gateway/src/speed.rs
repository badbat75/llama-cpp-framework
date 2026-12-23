//! Tokens per second (ARCHITECTURE.md, "The live traffic of each path", 2b) and the
//! tokens of one request (2c): the engines' counters, read while somebody watches
//! and this gateway has a request under way at a model, and the arithmetic over them. Only numbers are kept of
//! an answer: llama.cpp's slots may hold prompt and answer text.

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::Value;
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
    /// The counter the reading speed is taken from.
    read: Option<u64>,
    written: Option<u64>,
    /// Whether it writes its answer, else reads its prompt; `None`: unknown.
    writes: Option<bool>,
    /// How far into its prompt it is, the part kept from earlier included.
    prompt_read: Option<u64>,
    prompt_total: Option<u64>,
}

/// What one reading of an engine's counters shows.
pub(crate) struct Reading {
    requests: Vec<Request>,
    /// No count can be told to be one request's.
    untold: bool,
}

/// The tokens of the one request reading and of the one writing.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Counts {
    pub prompt_read: Option<u64>,
    pub prompt_total: Option<u64>,
    pub written: Option<u64>,
}

#[derive(Deserialize)]
struct LlamaSlot {
    id: Option<u64>,
    is_processing: bool,
    id_task: Option<i64>,
    n_prompt_tokens_processed: Option<u64>,
    n_prompt_tokens_cache: Option<Value>,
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
    prompt_total: Option<Value>,
    generated: Option<u64>,
    running: Option<Value>,
    outside_slots: Option<Value>,
    replicas: Option<IgnoredAny>,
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
                let written = slot.next_token.first().and_then(|next| next.n_decoded);
                let cached = slot.n_prompt_tokens_cache.as_ref().and_then(Value::as_u64);
                let processed = slot.n_prompt_tokens_processed;
                Some(Request {
                    id: (slot.id.unwrap_or(0), slot.id_task?),
                    read: processed,
                    written,
                    writes: Some(written.is_some_and(|n| n > 0)),
                    prompt_read: cached
                        .zip(processed)
                        .map(|(cached, processed)| cached.saturating_add(processed)),
                    prompt_total: None,
                })
            })
            .collect::<Option<_>>()
            .map(|requests| Reading {
                requests,
                untold: false,
            })
    }

    /// The body of Strata's `GET /metrics`; `None` for another shape.
    pub fn strata(body: &[u8]) -> Option<Reading> {
        let live = serde_json::from_slice::<StrataMetrics>(body).ok()?.live;
        // A 0 is read before the reused part of the prompt is known, so it is no
        // start of a speed.
        let request = |id, state: &str, read: Option<u64>, total, written| Request {
            id,
            read: read.filter(|n| *n > 0),
            written,
            writes: match state {
                "reading" => Some(false),
                "decoding" | "generating" => Some(true),
                _ => None,
            },
            prompt_read: read,
            prompt_total: total,
        };
        let mut requests: Vec<Request> = live
            .slots
            .iter()
            .filter(|slot| slot.state != "idle")
            .map(|slot| {
                request(
                    (slot.slot, slot.prompt_tokens.unwrap_or(0)),
                    &slot.state,
                    slot.prompt_read,
                    slot.prompt_tokens.and_then(|n| u64::try_from(n).ok()),
                    slot.generated,
                )
            })
            .collect();
        let above = |value: &Option<Value>, least| {
            value
                .as_ref()
                .and_then(Value::as_u64)
                .is_some_and(|n| n > least)
        };
        let mut untold = above(&live.outside_slots, 0);
        // With no slot serving, the request is in `live` itself.
        if requests.is_empty() {
            untold = above(&live.running, 1) || (live.running.is_none() && live.replicas.is_some());
            let state = live.state.as_deref();
            if state != Some("idle") {
                requests.push(request(
                    (u64::MAX, live.prompt_tokens.unwrap_or(0)),
                    state.unwrap_or_default(),
                    live.prompt_read,
                    live.prompt_total.as_ref().and_then(Value::as_u64),
                    live.generated,
                ));
            }
        }
        Some(Reading { requests, untold })
    }

    /// Each phase by itself: its count with exactly one request in it, never a
    /// sum; none at all with a request of unknown phase.
    pub fn counts(&self) -> Counts {
        if self.untold || self.requests.iter().any(|r| r.writes.is_none()) {
            return Counts::default();
        }
        let only = |writes| {
            let mut of = self.requests.iter().filter(|r| r.writes == Some(writes));
            of.next().filter(|_| of.next().is_none())
        };
        let reader = only(false);
        let prompt_read = reader.and_then(|r| r.prompt_read);
        Counts {
            prompt_read,
            prompt_total: reader
                .and_then(|r| r.prompt_total)
                .filter(|total| prompt_read.is_some_and(|read| *total >= read)),
            written: only(true).and_then(|r| r.written),
        }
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
        let sum: f64 = self
            .grown(window, counter)
            .map(|(tokens, span)| tokens as f64 / span.as_secs_f64())
            .sum();
        (sum > 0.0).then_some(sum)
    }

    /// For each request of the newest reading, what its counter grew since the
    /// oldest reading in `window` that shows the same request with its counter
    /// not gone back since, and the time that took.
    fn grown(
        &self,
        window: Duration,
        counter: fn(&Request) -> Option<u64>,
    ) -> impl Iterator<Item = (u64, Duration)> + '_ {
        let newest = self.0.back();
        newest
            .into_iter()
            .flat_map(|(now, reading)| reading.requests.iter().map(move |r| (*now, r)))
            .filter_map(move |(now, request)| {
                let last = counter(request)?;
                let mut first = (last, Duration::ZERO);
                for (then, reading) in self.0.iter().rev().skip(1) {
                    let age = now.duration_since(*then);
                    let count = reading
                        .requests
                        .iter()
                        .find(|r| r.id == request.id)
                        .and_then(counter);
                    match count {
                        Some(count) if age <= window && count <= first.0 => first = (count, age),
                        _ => break,
                    }
                }
                (first.1 >= LEAST_SPAN).then(|| (last - first.0, first.1))
            })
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
        let asked: Vec<u64> = models
            .iter()
            .map(|model| shared.traffic.generation(&backend, model))
            .collect();
        let body = get(address, "/metrics").await;
        let at = Instant::now();
        for (model, generation) in models.iter().zip(asked) {
            let mut reading = body.as_deref().and_then(Reading::strata);
            if let Some(reading) = &mut reading {
                reading.untold |= models.len() > 1;
            }
            shared
                .traffic
                .read(&backend, model, generation, at, reading);
        }
    } else {
        for model in &models {
            let name = pai_core::hf::percent_encode(model);
            let path = format!("/slots?model={name}&autoload=false");
            let generation = shared.traffic.generation(&backend, model);
            let body = get(address, &path).await;
            let reading = body.as_deref().and_then(Reading::llama);
            shared
                .traffic
                .read(&backend, model, generation, Instant::now(), reading);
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
