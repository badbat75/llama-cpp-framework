//! Tokens per second (ARCHITECTURE.md, "The live traffic of each path", 2b) and the
//! tokens of one request (2c): the engines' counters, read while this gateway has a
//! request under way at a model, and the arithmetic over them. Only numbers are kept of
//! an answer: llama.cpp's slots may hold prompt and answer text. The live points of
//! each configuration ("The history of the engines' speeds, and the live charts", 4)
//! are kept here too.

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::Value;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::MissedTickBehavior;

use crate::metrics::Timings;
use crate::{client, state, Shared};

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

    /// Per request, over the newest reading: the growth of the requests in
    /// each phase and the sum of their times, both readings of a request
    /// showing it in the phase, the answering's from its first token on.
    pub fn per_request(&self) -> Sums {
        let sum = |window, counter| {
            let (tokens, seconds) = self
                .grown(window, counter)
                .fold((0.0, 0.0), |(t, s), (tokens, span)| {
                    (t + tokens as f64, s + span.as_secs_f64())
                });
            (tokens > 0.0).then_some((tokens, seconds))
        };
        (
            sum(PROMPT_WINDOW, |r| {
                r.read.filter(|_| r.writes == Some(false))
            }),
            sum(ANSWER_WINDOW, |r| {
                r.written.filter(|n| *n > 0 && r.writes == Some(true))
            }),
        )
    }

    /// The requests' rates over `window`, added up.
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

/// The step of the live charts, in seconds, and the steps kept.
pub(crate) const STEP_S: u64 = 5;
pub(crate) const POINTS: usize = 60;

/// Tokens and the seconds they took.
pub(crate) type Sum = (f64, f64);

/// The reading's sum and the answering's.
pub(crate) type Sums = (Option<Sum>, Option<Sum>);

/// The figures of one chart by the start of their step, each a live reading
/// (`true`) or the ended answers' sum.
type Line = BTreeMap<u64, (bool, Sum)>;

/// The start of the step of `at_s`, in Unix seconds.
fn step_of(at_s: u64) -> u64 {
    at_s / STEP_S * STEP_S
}

/// Drops the steps that left the chart by the step `at`, and those later than
/// it: a clock set back, and what is later than now is no past of this chart.
fn trim(line: &mut Line, at: u64) {
    line.retain(|step, _| *step <= at && step + STEP_S * POINTS as u64 > at);
}

/// The live points of one configuration at one backend.
#[derive(Default)]
pub(crate) struct Chart {
    prompt: Line,
    generation: Line,
}

impl Chart {
    /// The live reading made at `at_s`, in Unix seconds.
    pub fn live(&mut self, at_s: u64, sums: Sums) {
        let at = step_of(at_s);
        for (line, sum) in [(&mut self.prompt, sums.0), (&mut self.generation, sums.1)] {
            if let Some(sum) = sum {
                line.insert(at, (true, sum));
            }
            trim(line, at);
        }
    }

    /// An answer that ended: it fills the steps that have no live reading.
    pub fn ended(&mut self, answer: &pai_core::speeds::Answer) {
        for (step, sums) in pai_core::speeds::spread(answer, STEP_S) {
            for (line, (tokens, seconds)) in [
                (&mut self.prompt, (sums.prompt_tokens, sums.prompt_s)),
                (&mut self.generation, (sums.gen_tokens, sums.gen_s)),
            ] {
                if tokens > 0.0 && seconds > 0.0 {
                    let (live, sum) = line.entry(step).or_default();
                    if !*live {
                        *sum = (sum.0 + tokens, sum.1 + seconds);
                    }
                }
            }
        }
        let at = step_of(answer.end_us / 1_000_000);
        trim(&mut self.prompt, at);
        trim(&mut self.generation, at);
    }

    /// The reading's points and the answering's, `POINTS` each, oldest first,
    /// the last the step of `now_s`.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn points(&self, now_s: u64) -> (Vec<Option<Sum>>, Vec<Option<Sum>>) {
        let first = first_step(now_s);
        let of = |line: &Line| {
            (0..POINTS as u64)
                .map(|i| line.get(&(first + i * STEP_S)).map(|(_, sum)| *sum))
                .collect()
        };
        (of(&self.prompt), of(&self.generation))
    }
}

/// The start of the oldest step of a chart read at `now_s`.
#[cfg_attr(not(unix), allow(dead_code))]
fn first_step(now_s: u64) -> u64 {
    step_of(now_s).saturating_sub((POINTS as u64 - 1) * STEP_S)
}

/// The wall clock, in microseconds since the Unix epoch.
pub(crate) fn unix_us() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_micros() as u64)
}

/// The chart of each backend and configuration, with the model's name last given.
#[derive(Default)]
pub(crate) struct Charts(Mutex<BTreeMap<(String, String), (String, Chart)>>);

impl Charts {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<(String, String), (String, Chart)>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update(&self, backend: &str, config: &str, name: &str, with: impl FnOnce(&mut Chart)) {
        let mut charts = self.lock();
        let (last, chart) = charts
            .entry((backend.to_string(), config.to_string()))
            .or_default();
        *last = name.to_string();
        with(chart);
    }

    pub fn live(&self, backend: &str, config: &str, name: &str, sums: Sums) {
        if sums != (None, None) {
            // The time is taken under the lock, here and in `ended`: no write is
            // earlier than a step already written.
            self.update(backend, config, name, |chart| {
                chart.live(unix_us() / 1_000_000, sums)
            });
        }
    }

    /// An answer that ends now, whatever its `end_us` says.
    pub fn ended(&self, backend: &str, config: &str, name: &str, answer: pai_core::speeds::Answer) {
        self.update(backend, config, name, |chart| {
            chart.ended(&pai_core::speeds::Answer {
                end_us: unix_us(),
                ..answer
            })
        });
    }

    /// Drops the charts whose backend or configuration `answer` no longer has.
    pub fn keep(&self, answer: &state::Answer) {
        self.lock().retain(|(backend, config), _| {
            answer.backends.iter().any(|row| {
                row.name == *backend
                    && row
                        .models
                        .iter()
                        .any(|model| model.config.as_ref() == Some(config))
            })
        });
    }

    /// The admin socket's answer: a series for each backend and configuration of
    /// `answer`, silent or not.
    #[cfg(unix)]
    pub fn frame(&self, answer: Option<&state::Answer>) -> Value {
        use serde_json::json;
        let now_s = unix_us() / 1_000_000;
        let place = |sum: Option<Sum>| match sum {
            Some((tokens, seconds)) => json!({"tokens": tokens, "seconds": seconds}),
            None => Value::Null,
        };
        let served: BTreeMap<(&str, &str), &str> = answer
            .into_iter()
            .flat_map(|answer| &answer.backends)
            .flat_map(|row| {
                row.models.iter().filter_map(|model| {
                    let config = model.config.as_deref()?;
                    Some(((row.name.as_str(), config), model.name.as_str()))
                })
            })
            .collect();
        let charts = self.lock();
        let silent = Chart::default();
        let series: Vec<Value> = served
            .into_iter()
            .map(|((backend, config), model)| {
                let kept = charts.get(&(backend.to_string(), config.to_string()));
                let (name, chart) =
                    kept.map_or((model, &silent), |(name, chart)| (name.as_str(), chart));
                let (prompt, generation) = chart.points(now_s);
                json!({
                    "backend": backend, "config": config, "name": name,
                    "prefill": prompt.into_iter().map(place).collect::<Vec<_>>(),
                    "generation": generation.into_iter().map(place).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({"start": first_step(now_s), "series": series})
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

/// Reads, each `every`, the engines of the models that serve a request, watched or
/// not: one task per backend, and none while its last is running.
pub(crate) async fn watch_engines(shared: Arc<Shared>, every: Duration) {
    let mut ticks = tokio::time::interval(every);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut reads = JoinSet::new();
    let mut busy: BTreeMap<String, AbortHandle> = BTreeMap::new();
    loop {
        ticks.tick().await;
        while reads.try_join_next().is_some() {}
        busy.retain(|_, read| !read.is_finished());
        let Some(answer) = shared.current() else {
            shared.traffic.forget_live(|_| false);
            continue;
        };
        // A backend that left the answer is read no more: no frozen figure.
        shared
            .traffic
            .forget_live(|backend| answer.backends.iter().any(|row| row.name == backend));
        shared.charts.keep(&answer);
        for (backend, models) in shared.traffic.serving() {
            let row = answer.backends.iter().find(|row| row.name == backend);
            let Some(row) = row else {
                continue;
            };
            let address = row.address;
            let models: Vec<(String, Option<String>)> = models
                .into_iter()
                .map(|model| {
                    let config = row
                        .models
                        .iter()
                        .find(|m| m.name == model)
                        .and_then(|m| m.config.clone());
                    (model, config)
                })
                .collect();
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
    models: Vec<(String, Option<String>)>,
) {
    if backend.starts_with(pai_core::gateway_cfg::STRATA_ROW_PREFIX) {
        // One answer for the engine, whatever the name.
        let asked: Vec<u64> = models
            .iter()
            .map(|(model, _)| shared.traffic.generation(&backend, model))
            .collect();
        let body = get(address, "/metrics").await;
        let at = Instant::now();
        for ((model, config), generation) in models.iter().zip(asked) {
            let mut reading = body.as_deref().and_then(Reading::strata);
            if let Some(reading) = &mut reading {
                reading.untold |= models.len() > 1;
            }
            let sums = shared
                .traffic
                .read(&backend, model, generation, at, reading);
            // With two names served, no request can be told to be either's.
            if let Some(config) = config.as_ref().filter(|_| models.len() == 1) {
                shared.charts.live(&backend, config, model, sums);
            }
        }
    } else {
        for (model, config) in &models {
            let name = pai_core::hf::percent_encode(model);
            let path = format!("/slots?model={name}&autoload=false");
            let generation = shared.traffic.generation(&backend, model);
            let body = get(address, &path).await;
            let reading = body.as_deref().and_then(Reading::llama);
            let sums = shared
                .traffic
                .read(&backend, model, generation, Instant::now(), reading);
            if let Some(config) = config {
                shared.charts.live(&backend, config, model, sums);
            }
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
