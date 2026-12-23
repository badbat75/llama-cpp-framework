//! The gateway's Prometheus metrics (ARCHITECTURE.md, "Metrics"): the families
//! of the design's table, fed where the request's log line is written (line.rs),
//! rendered as the text format 0.0.4 on `GET /metrics`. Written by hand, no
//! client library; the text is read by every collector and by eye. In memory,
//! zero at each start: keeping history is the collector's.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;

use crate::probe::Class;
use crate::router;
use crate::state::{Answer, BackendState};
use crate::Shared;

/// The prefix every metric name carries (ARCHITECTURE.md, "Metrics").
const PREFIX: &str = "pai_gateway_";

/// The content type of the text format 0.0.4.
const CONTENT: &str = "text/plain; version=0.0.4";

/// The histogram buckets of the design (ARCHITECTURE.md, "Metrics"), in seconds.
const BUCKETS: [f64; 12] = [
    0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0, 600.0,
];

// The names of the table below; the counters the feeds write are keyed by them.
const REQUESTS: &str = "requests_total";
const PROCESSED: &str = "prompt_tokens_processed_total";
const PROMPT_SECONDS: &str = "prompt_seconds_total";
const CACHED: &str = "prompt_tokens_cached_total";
const GENERATED: &str = "generated_tokens_total";
const STEPS: &str = "generation_steps_total";
const GENERATION_SECONDS: &str = "generation_seconds_total";
const DRAFT: &str = "draft_tokens_total";
const DRAFT_ACCEPTED: &str = "draft_tokens_accepted_total";
const UNTIMED_PROMPT: &str = "untimed_prompt_tokens_total";
const UNTIMED_GENERATED: &str = "untimed_generated_tokens_total";
const FIRST_BYTE: &str = "first_byte_seconds";
const REQUEST_SECONDS: &str = "request_seconds";
const IN_FLIGHT: &str = "in_flight";
const BACKEND_UP: &str = "backend_up";
const FAILOVERS: &str = "failovers_total";
const QUEUED: &str = "queued";
const WAITING: &str = "waiting";
const SWITCH_WAIT: &str = "switch_wait_seconds";
const CONFIG_AGE: &str = "config_age_seconds";
const BUILD_INFO: &str = "build_info";

/// The type of a family, as the text format names it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Counter,
    Gauge,
    Histogram,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Counter => "counter",
            Kind::Gauge => "gauge",
            Kind::Histogram => "histogram",
        }
    }
}

/// Where a family's samples come from; its labels follow from it.
enum Feed {
    /// One sample per label combination of the ended requests.
    Requests,
    /// A counter of every (model, backend) series it moved for.
    Counter,
    /// A histogram of every (model, backend) series.
    Histogram(Which),
    /// The requests in flight at each backend, from the load table.
    InFlight,
    /// The answer's running backends and their health.
    BackendUp,
    /// The requests whose log line has `retried: true`, by model.
    Failovers,
    /// The age of the installed answer.
    ConfigAge,
    /// The requests waiting for a place.
    Queued,
    /// The requests held for an engine, by model.
    Waiting,
    /// The time the requests were held, by model.
    SwitchWait,
    /// The gateway's version.
    BuildInfo,
}

/// Which of the two per-request histograms a family is.
#[derive(Clone, Copy)]
enum Which {
    FirstByte,
    Request,
}

/// One family of the design's table (ARCHITECTURE.md, "Metrics"): adding a
/// metric is one row here, and the rendering reads from it.
struct Family {
    name: &'static str,
    kind: Kind,
    help: &'static str,
    feed: Feed,
}

/// The design's table. The help texts are the collector's, literal in the code
/// (they are read by programs); the names are stable, a changed meaning takes a
/// new name.
const FAMILIES: &[Family] = &[
    Family {
        name: REQUESTS,
        kind: Kind::Counter,
        help: "Requests ended, by model, backend, route, status and outcome.",
        feed: Feed::Requests,
    },
    Family {
        name: PROCESSED,
        kind: Kind::Counter,
        help: "Prompt tokens processed, cache excluded.",
        feed: Feed::Counter,
    },
    Family {
        name: PROMPT_SECONDS,
        kind: Kind::Counter,
        help: "Seconds the backends spent on the prompts.",
        feed: Feed::Counter,
    },
    Family {
        name: CACHED,
        kind: Kind::Counter,
        help: "Prompt tokens served from the cache.",
        feed: Feed::Counter,
    },
    Family {
        name: GENERATED,
        kind: Kind::Counter,
        help: "Tokens generated.",
        feed: Feed::Counter,
    },
    Family {
        name: STEPS,
        kind: Kind::Counter,
        help: "Generation steps: the first token is free, so max(predicted_n - 1, 0).",
        feed: Feed::Counter,
    },
    Family {
        name: GENERATION_SECONDS,
        kind: Kind::Counter,
        help: "Seconds the backends spent generating.",
        feed: Feed::Counter,
    },
    Family {
        name: DRAFT,
        kind: Kind::Counter,
        help: "Draft tokens proposed.",
        feed: Feed::Counter,
    },
    Family {
        name: DRAFT_ACCEPTED,
        kind: Kind::Counter,
        help: "Draft tokens accepted.",
        feed: Feed::Counter,
    },
    Family {
        name: UNTIMED_PROMPT,
        kind: Kind::Counter,
        help: "Prompt tokens of answers that name no timings.",
        feed: Feed::Counter,
    },
    Family {
        name: UNTIMED_GENERATED,
        kind: Kind::Counter,
        help: "Generated tokens of answers that name no timings.",
        feed: Feed::Counter,
    },
    Family {
        name: FIRST_BYTE,
        kind: Kind::Histogram,
        help: "Time to the first body byte that is not an SSE comment, streams only.",
        feed: Feed::Histogram(Which::FirstByte),
    },
    Family {
        name: REQUEST_SECONDS,
        kind: Kind::Histogram,
        help: "Time from the request's arrival to its end.",
        feed: Feed::Histogram(Which::Request),
    },
    Family {
        name: IN_FLIGHT,
        kind: Kind::Gauge,
        help: "Requests in flight at each backend.",
        feed: Feed::InFlight,
    },
    Family {
        name: BACKEND_UP,
        kind: Kind::Gauge,
        help: "1 when the backend is up at its last probe.",
        feed: Feed::BackendUp,
    },
    Family {
        name: FAILOVERS,
        kind: Kind::Counter,
        help: "Requests retried on another backend.",
        feed: Feed::Failovers,
    },
    Family {
        name: QUEUED,
        kind: Kind::Gauge,
        help: "Requests waiting for a place.",
        feed: Feed::Queued,
    },
    Family {
        name: WAITING,
        kind: Kind::Gauge,
        help: "Requests held while the engines switch.",
        feed: Feed::Waiting,
    },
    Family {
        name: SWITCH_WAIT,
        kind: Kind::Histogram,
        help: "Time a held request waited for its engine.",
        feed: Feed::SwitchWait,
    },
    Family {
        name: CONFIG_AGE,
        kind: Kind::Gauge,
        help: "Seconds since the source's answer was installed.",
        feed: Feed::ConfigAge,
    },
    Family {
        name: BUILD_INFO,
        kind: Kind::Gauge,
        help: "1, labeled with the gateway's version.",
        feed: Feed::BuildInfo,
    },
];

/// One answer's `timings` object, as llama.cpp's server names it (ARCHITECTURE.md,
/// "Metrics", the v1.1.0 fields). A field is read only where the answer names it.
#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct Timings {
    /// Tokens processed, cache excluded (`prompt_n`).
    pub prompt_n: Option<u64>,
    /// Milliseconds on the prompt (`prompt_ms`).
    pub prompt_ms: Option<f64>,
    /// Tokens served from the prompt cache (`cache_n`).
    pub cache_n: Option<u64>,
    /// Tokens generated (`predicted_n`).
    pub predicted_n: Option<u64>,
    /// Milliseconds generating (`predicted_ms`).
    pub predicted_ms: Option<f64>,
    /// Draft tokens proposed (`draft_n`), only where a draft ran.
    pub draft_n: Option<u64>,
    /// Draft tokens accepted (`draft_n_accepted`).
    pub draft_n_accepted: Option<u64>,
}

impl Timings {
    /// Whether no field was read from the answer's `timings` object.
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// One answer's `usage`, in either spelling: the tokens it names, and the cached
/// ones its details carry.
#[derive(Default, Clone, Copy)]
pub(crate) struct Usage {
    pub prompt: Option<u64>,
    pub completion: Option<u64>,
    pub cached: Option<u64>,
}

/// One ended request's facts, from its log line: fed to the registry where the
/// line is written, so a request is in the text or in neither.
pub(crate) struct Record<'a> {
    pub model: Option<&'a str>,
    pub backend: Option<&'a str>,
    pub route: &'a str,
    pub status: u16,
    pub outcome: &'static str,
    pub seconds: f64,
    /// The first body byte's time, streams only.
    pub first_byte_seconds: Option<f64>,
    pub timings: Option<Timings>,
    pub usage: Usage,
    /// Whether the request's log line has `retried: true`.
    pub retried: bool,
}

/// The metrics of this gateway: everything the text answers with, in memory.
#[derive(Default)]
pub(crate) struct Registry {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// `requests_total`, by its labels.
    requests: BTreeMap<RequestLabels, u64>,
    /// The per-model families, by (model, backend).
    models: BTreeMap<(String, String), Models>,
    /// `failovers_total`, by model.
    failovers: BTreeMap<String, u64>,
    /// `waiting`, by model.
    waiting: BTreeMap<String, u64>,
    /// `switch_wait_seconds`, by model.
    switch_wait: BTreeMap<String, Histogram>,
}

/// The labels of one `requests_total` sample.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct RequestLabels {
    model: String,
    backend: String,
    route: String,
    status: u16,
    outcome: &'static str,
}

/// What one (model, backend) series holds.
#[derive(Default)]
struct Models {
    /// The counters that moved for it, by family name.
    counters: BTreeMap<&'static str, f64>,
    first_byte: Histogram,
    request: Histogram,
}

#[derive(Default)]
struct Histogram {
    /// Cumulative counts, one per bucket plus `+Inf`.
    counts: [u64; BUCKETS.len() + 1],
    sum: f64,
}

impl Histogram {
    /// Counts one observation in the buckets and in the sum.
    fn observe(&mut self, value: f64) {
        self.sum += value;
        for (at, bound) in BUCKETS.iter().enumerate() {
            if value <= *bound {
                self.counts[at] += 1;
            }
        }
        self.counts[BUCKETS.len()] += 1;
    }
}

impl Registry {
    /// Counts one more request held for `model`, and returns the label it is
    /// counted under, bounded as in [`Registry::record`].
    pub(crate) fn wait_started(&self, answer: Option<&Answer>, model: Option<&str>) -> String {
        let label = model
            .filter(|model| holds_model(answer, model))
            .unwrap_or_default()
            .to_string();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *state.waiting.entry(label.clone()).or_insert(0) += 1;
        label
    }

    /// One request held under `label` waits no longer, after `seconds`; `None`
    /// for one that was not held after all.
    pub(crate) fn wait_ended(&self, label: &str, seconds: Option<f64>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = state.waiting.get_mut(label) {
            *count = count.saturating_sub(1);
        }
        if let Some(seconds) = seconds {
            let hist = state.switch_wait.entry(label.to_string()).or_default();
            hist.observe(seconds);
        }
    }

    /// Feeds one ended request. A model or a backend the source's answer does not
    /// hold becomes an empty label, and a route that is no relay route an empty
    /// one, so a client cannot create a series (ARCHITECTURE.md, "Metrics",
    /// cardinality).
    pub(crate) fn record(&self, answer: Option<&Answer>, rec: Record) {
        let model = rec
            .model
            .filter(|model| holds_model(answer, model))
            .unwrap_or_default();
        let backend = rec
            .backend
            .filter(|backend| holds_backend(answer, backend))
            .unwrap_or_default();
        let route = if router::RELAY_ROUTES.contains(&rec.route) {
            rec.route
        } else {
            ""
        };
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *state
            .requests
            .entry(RequestLabels {
                model: model.to_string(),
                backend: backend.to_string(),
                route: route.to_string(),
                status: rec.status,
                outcome: rec.outcome,
            })
            .or_insert(0) += 1;
        if rec.retried {
            *state.failovers.entry(model.to_string()).or_insert(0) += 1;
        }
        let models = state
            .models
            .entry((model.to_string(), backend.to_string()))
            .or_default();
        models.request.observe(rec.seconds);
        if let Some(seconds) = rec.first_byte_seconds {
            models.first_byte.observe(seconds);
        }
        match rec.timings {
            Some(timings) => feed_timings(&mut models.counters, timings),
            None => feed_usage(&mut models.counters, rec.usage),
        }
    }
}

/// Whether the source's answer holds the model name: only names the answer holds
/// become labels.
fn holds_model(answer: Option<&Answer>, model: &str) -> bool {
    answer.is_some_and(|answer| {
        answer
            .backends
            .iter()
            .any(|backend| backend.models.iter().any(|m| m.name == model))
    })
}

/// Whether the source's answer holds the backend name.
fn holds_backend(answer: Option<&Answer>, backend: &str) -> bool {
    answer.is_some_and(|answer| answer.backends.iter().any(|b| b.name == backend))
}

/// Whether a `*_ms` timing moves a seconds counter: negative or not finite, it
/// moves none (a counter only grows; a lying backend must not make one fall or
/// print `inf`).
fn moves_seconds(ms: f64) -> bool {
    ms.is_finite() && ms >= 0.0
}

/// The counters a `timings` object moves: processed and cached apart, the rate's
/// two counters for prompt and generation, the steps, and the draft's pair where
/// a draft ran.
fn feed_timings(counters: &mut BTreeMap<&'static str, f64>, timings: Timings) {
    if let Some(n) = timings.prompt_n {
        add(counters, PROCESSED, n as f64);
    }
    if let Some(ms) = timings.prompt_ms {
        if moves_seconds(ms) {
            add(counters, PROMPT_SECONDS, ms / 1000.0);
        }
    }
    if let Some(n) = timings.cache_n {
        add(counters, CACHED, n as f64);
    }
    if let Some(n) = timings.predicted_n {
        add(counters, GENERATED, n as f64);
        add(counters, STEPS, n.saturating_sub(1) as f64);
    }
    if let Some(ms) = timings.predicted_ms {
        if moves_seconds(ms) {
            add(counters, GENERATION_SECONDS, ms / 1000.0);
        }
    }
    if let Some(n) = timings.draft_n {
        add(counters, DRAFT, n as f64);
        add(
            counters,
            DRAFT_ACCEPTED,
            timings.draft_n_accepted.unwrap_or(0) as f64,
        );
    }
}

/// The counters an answer with `usage` and no `timings` moves: the untimed pair,
/// with the cached tokens taken out of the prompt's and into the cached counter.
fn feed_usage(counters: &mut BTreeMap<&'static str, f64>, usage: Usage) {
    if usage.prompt.is_none() && usage.completion.is_none() {
        return;
    }
    if let Some(n) = usage.cached {
        add(counters, CACHED, n as f64);
    }
    if let Some(n) = usage.prompt {
        add(
            counters,
            UNTIMED_PROMPT,
            n.saturating_sub(usage.cached.unwrap_or(0)) as f64,
        );
    }
    if let Some(n) = usage.completion {
        add(counters, UNTIMED_GENERATED, n as f64);
    }
}

fn add(counters: &mut BTreeMap<&'static str, f64>, name: &'static str, value: f64) {
    *counters.entry(name).or_insert(0.0) += value;
}

/// The answer of `GET /metrics`: the text, in the text format's content type.
pub(crate) fn answer(shared: &Shared) -> axum::response::Response {
    (
        StatusCode::OK,
        [(CONTENT_TYPE, HeaderValue::from_static(CONTENT))],
        text(shared),
    )
        .into_response()
}

/// The text of `GET /metrics` (ARCHITECTURE.md, "Metrics"): every family of the
/// table in order, its HELP and TYPE first, then its samples, in the text format
/// 0.0.4 (https://prometheus.io/docs/instrumenting/exposition_formats/).
fn text(shared: &Shared) -> String {
    let table = shared.lock();
    let state = table
        .metrics
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut out = String::new();
    for family in FAMILIES {
        out.push_str("# HELP ");
        out.push_str(PREFIX);
        out.push_str(family.name);
        out.push(' ');
        out.push_str(family.help);
        out.push('\n');
        out.push_str("# TYPE ");
        out.push_str(PREFIX);
        out.push_str(family.name);
        out.push(' ');
        out.push_str(family.kind.word());
        out.push('\n');
        match &family.feed {
            Feed::Requests => {
                for (labels, count) in &state.requests {
                    sample(
                        &mut out,
                        family.name,
                        &[
                            ("model", &labels.model),
                            ("backend", &labels.backend),
                            ("route", &labels.route),
                            ("status", &labels.status.to_string()),
                            ("outcome", labels.outcome),
                        ],
                        *count as f64,
                    );
                }
            }
            Feed::Counter => {
                for ((model, backend), models) in &state.models {
                    if let Some(value) = models.counters.get(family.name) {
                        sample(
                            &mut out,
                            family.name,
                            &[("model", model), ("backend", backend)],
                            *value,
                        );
                    }
                }
            }
            Feed::Histogram(which) => {
                for ((model, backend), models) in &state.models {
                    let hist = match which {
                        Which::FirstByte => &models.first_byte,
                        Which::Request => &models.request,
                    };
                    let labels = [("model", model.as_str()), ("backend", backend)];
                    histogram(&mut out, family.name, &labels, hist);
                }
            }
            Feed::InFlight => {
                let mut names: BTreeSet<&String> = table.load.keys().collect();
                if let Some(answer) = &table.answer {
                    names.extend(
                        answer
                            .backends
                            .iter()
                            .filter(|backend| backend.state == BackendState::Running)
                            .map(|backend| &backend.name),
                    );
                }
                for name in names {
                    let in_flight = table.load.get(name).map_or(0, |load| load.in_flight());
                    sample(
                        &mut out,
                        family.name,
                        &[("backend", name)],
                        in_flight as f64,
                    );
                }
            }
            Feed::BackendUp => {
                if let Some(answer) = &table.answer {
                    for backend in answer
                        .backends
                        .iter()
                        .filter(|backend| backend.state == BackendState::Running)
                    {
                        let up = table
                            .health
                            .get(&backend.name)
                            .is_some_and(|health| health.class() == Class::Up);
                        sample(
                            &mut out,
                            family.name,
                            &[("backend", &backend.name)],
                            if up { 1.0 } else { 0.0 },
                        );
                    }
                }
            }
            Feed::ConfigAge => {
                if let Some(installed) = table.installed {
                    // Cut to milliseconds: the gauge is a seconds-since figure,
                    // and a long float would put noise in the text.
                    out.push_str(&format!(
                        "{}{} {:.3}\n",
                        PREFIX,
                        family.name,
                        installed.elapsed().as_secs_f64()
                    ));
                }
            }
            Feed::Failovers => {
                for (model, count) in &state.failovers {
                    sample(&mut out, family.name, &[("model", model)], *count as f64);
                }
            }
            Feed::Queued => {
                sample(
                    &mut out,
                    family.name,
                    &[],
                    shared.waiting.load(Ordering::SeqCst) as f64,
                );
            }
            Feed::Waiting => {
                for (model, count) in &state.waiting {
                    sample(&mut out, family.name, &[("model", model)], *count as f64);
                }
            }
            Feed::SwitchWait => {
                for (model, hist) in &state.switch_wait {
                    histogram(&mut out, family.name, &[("model", model)], hist);
                }
            }
            Feed::BuildInfo => {
                sample(
                    &mut out,
                    family.name,
                    &[("version", env!("CARGO_PKG_VERSION"))],
                    1.0,
                );
            }
        }
    }
    out
}

/// One histogram's samples: the buckets in order, ending at `+Inf`, then the sum
/// and the count of the same series.
fn histogram(out: &mut String, family: &str, labels: &[(&str, &str)], hist: &Histogram) {
    let bucket = format!("{family}_bucket");
    let bounds = BUCKETS.iter().map(|bound| num(*bound));
    for (le, count) in bounds.chain(["+Inf".to_string()]).zip(hist.counts) {
        let mut with_le = labels.to_vec();
        with_le.push(("le", &le));
        sample(out, &bucket, &with_le, count as f64);
    }
    sample(out, &format!("{family}_sum"), labels, hist.sum);
    sample(
        out,
        &format!("{family}_count"),
        labels,
        hist.counts[BUCKETS.len()] as f64,
    );
}

/// One sample line: the name, its labels escaped by the format's rule, the value.
fn sample(out: &mut String, name: &str, labels: &[(&str, &str)], value: f64) {
    out.push_str(PREFIX);
    out.push_str(name);
    if !labels.is_empty() {
        out.push('{');
        for (at, (label, val)) in labels.iter().enumerate() {
            if at != 0 {
                out.push(',');
            }
            out.push_str(label);
            out.push_str("=\"");
            out.push_str(&escape(val));
            out.push('"');
        }
        out.push('}');
    }
    out.push(' ');
    out.push_str(&num(value));
    out.push('\n');
}

/// A label value by the text format's rule: a backslash, a quote and a newline
/// are escaped (the design: model and backend are escaped).
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

/// A sample's value: cut to microseconds and trimmed, so no long float noise
/// lands in the text.
fn num(value: f64) -> String {
    // The trim stops at the point, so an integer part keeps its zeros: "100.000000"
    // becomes "100", not "1".
    let text = format!("{:.6}", value);
    let trimmed = text.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_string()
}
