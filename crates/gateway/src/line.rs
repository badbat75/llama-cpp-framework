//! One request's log line (ARCHITECTURE.md, "The request log"), written when the
//! guard drops: at the end of the answer, or when the request is cut, which no
//! other path can miss.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use axum::extract::ConnectInfo;
use axum::http::header::USER_AGENT;
use axum::http::request::Parts;
use axum::response::Response;

use crate::hold::Wait;
use crate::metrics::{self, Timings, Usage};
use crate::router;
use crate::state::Served;
use crate::traffic::Flow;
use crate::{log, speed, Shared};

/// The status a line names when the client left before any status was sent.
const CLIENT_GONE_STATUS: u16 = 499;

/// Raised by the listener before it cuts what is past its stop grace; a request
/// dropped while it is up is logged as `shutdown`.
#[derive(Clone)]
pub(crate) struct Cut(pub Arc<AtomicBool>);

/// What a held request and whoever answers its client tell each other.
#[derive(Default)]
pub(crate) struct Waiting {
    /// The request is held for an engine now.
    pub held: AtomicBool,
    /// The client has its 200 already (GW7b1): the line's status, whatever the
    /// end turns out to be.
    pub kept: AtomicBool,
}

pub(crate) struct RequestLine {
    shared: Arc<Shared>,
    pub started: Instant,
    route: String,
    user_agent: Option<String>,
    client: Option<String>,
    cut: Option<Cut>,
    pub waiting: Arc<Waiting>,
    pub key: Option<String>,
    pub model: Option<String>,
    /// The tag asked for, once one was resolved to `model`.
    pub tag: Option<String>,
    pub backend: Option<String>,
    /// What serves the model on that backend.
    pub served: Served,
    pub retried: Option<bool>,
    /// The time waiting for a place (GQ1a); present only when the request waited.
    pub queued_ms: Option<u128>,
    /// The wait of a request held for an engine, while it lasts.
    pub wait: Option<Wait>,
    /// The time held for an engine (GW7b2), once the wait ended.
    waited_ms: Option<u128>,
    pub stream: Option<bool>,
    pub first_byte_ms: Option<u128>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    /// The answer's `timings`, for the metrics (ARCHITECTURE.md, "Metrics").
    pub timings: Option<Timings>,
    /// The answer's `usage`, for the metrics.
    pub usage: Usage,
    pub status: Option<u16>,
    /// Set when the answer reached its end; a line dropped before is a cut request.
    pub finished: bool,
    /// An outcome the answer's own status does not tell.
    pub outcome: Option<&'static str>,
    /// The request's count in the live traffic, gone with the line.
    pub flow: Flow,
}

impl RequestLine {
    pub fn new(shared: &Arc<Shared>, parts: &Parts) -> RequestLine {
        // The peer, when the listener recorded it; a request built in process has none.
        let client = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(peer)| peer.to_string());
        RequestLine {
            shared: shared.clone(),
            started: Instant::now(),
            route: parts.uri.path().to_string(),
            user_agent: parts
                .headers
                .get(USER_AGENT)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string),
            client,
            cut: parts.extensions.get::<Cut>().cloned(),
            waiting: Arc::default(),
            key: None,
            model: None,
            tag: None,
            backend: None,
            served: Served::default(),
            retried: None,
            queued_ms: None,
            wait: None,
            waited_ms: None,
            stream: None,
            first_byte_ms: None,
            prompt_tokens: None,
            completion_tokens: None,
            timings: None,
            usage: Usage::default(),
            status: None,
            finished: false,
            outcome: None,
            flow: Flow::new(shared, parts.uri.path()),
        }
    }

    /// The request waits for an engine no longer.
    pub fn end_wait(&mut self) {
        if let Some(wait) = self.wait.take() {
            self.waited_ms = Some(wait.since.elapsed().as_millis());
        }
    }

    /// Ends the line with `response`, whole: its status is the line's.
    pub fn send(mut self, response: Response) -> Response {
        self.status = Some(response.status().as_u16());
        self.finished = true;
        response
    }
}

impl Drop for RequestLine {
    fn drop(&mut self) {
        self.end_wait();
        let outcome = match (self.outcome, self.finished) {
            (Some(outcome), _) => outcome,
            (None, false)
                if self
                    .cut
                    .as_ref()
                    .is_some_and(|c| c.0.load(Ordering::SeqCst)) =>
            {
                "shutdown"
            }
            (None, false) => "client-closed",
            (None, true) => match self.status {
                Some(status) if (200..300).contains(&status) => "done",
                Some(502 | 504) => "upstream-error",
                _ => "refused",
            },
        };
        let status = match outcome {
            _ if self.waiting.kept.load(Ordering::SeqCst) => Some(200),
            "client-closed" => self.status.or(Some(CLIENT_GONE_STATUS)),
            _ => self.status,
        };
        let line = log::request(&log::Request {
            route: &self.route,
            status,
            outcome,
            ms: self.started.elapsed().as_millis(),
            user_agent: self.user_agent.as_deref(),
            key: self.key.as_deref(),
            client: self.client.as_deref(),
            model: self.model.as_deref(),
            tag: self.tag.as_deref(),
            backend: self.backend.as_deref(),
            retried: self.retried,
            queued_ms: self.queued_ms,
            waited_ms: self.waited_ms,
            stream: self.stream,
            first_byte_ms: self.first_byte_ms,
            prompt_tokens: self.prompt_tokens,
            completion_tokens: self.completion_tokens,
            config: self.served.config.as_deref(),
            engine_version: self.served.engine_version.as_deref(),
            settings: self.served.settings.as_deref(),
            timings: self.timings,
        });
        self.shared.log.line(&line);
        if outcome == "done" {
            if let (Some(backend), Some(model), Some(timings)) =
                (&self.backend, &self.model, &self.timings)
            {
                self.shared
                    .traffic
                    .finished(backend, model, speed::last(timings));
                if let Some(config) = &self.served.config {
                    let answer = pai_core::speeds::Answer {
                        ms: self.started.elapsed().as_millis() as u64,
                        prompt_n: timings.prompt_n,
                        prompt_ms: timings.prompt_ms,
                        cache_n: timings.cache_n,
                        predicted_n: timings.predicted_n,
                        predicted_ms: timings.predicted_ms,
                        ..Default::default()
                    };
                    self.shared.charts.ended(backend, config, model, answer);
                }
            }
        }
        // The scrape itself is no traffic: it feeds no series, or the collector's
        // own requests would count in what they scrape.
        if self.route != router::METRICS_ROUTE {
            // Without the switch's wait, which is not the engine's speed.
            let waited = self.waited_ms.unwrap_or(0);
            let first_byte = if self.stream == Some(true) {
                self.first_byte_ms
                    .map(|ms| ms.saturating_sub(waited) as f64 / 1000.0)
            } else {
                None
            };
            self.shared.record(metrics::Record {
                model: self.model.as_deref(),
                backend: self.backend.as_deref(),
                route: &self.route,
                status: status.unwrap_or(0),
                outcome,
                seconds: self.started.elapsed().as_secs_f64(),
                first_byte_seconds: first_byte,
                timings: self.timings,
                usage: self.usage,
                retried: self.retried == Some(true),
            });
        }
    }
}
