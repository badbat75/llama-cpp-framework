//! The hold (ARCHITECTURE.md "Switching engines", "In the gateway"): a request for
//! a model only an engine that is not serving could answer waits while the manager
//! switches. It is wanted in the `EngineSync` report as long as it is held, counts
//! in no queue and at no backend, and gives its place back, but for the grace of a
//! close. Every change of what it is judged by wakes it; its own timers end it.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, Response, StatusCode};
use pai_core::strings::t;
use tokio::sync::OwnedSemaphorePermit;

use crate::balance::Stance;
use crate::line::{RequestLine, Waiting};
use crate::router::refusal;
use crate::traffic::Phase;
use crate::Shared;

/// The `Retry-After` of the refusals that no verdict gives one, until the manager
/// gives another.
pub(crate) const RETRY: u64 = 30;

/// One held request. It counts in [`crate::Gateway::held`] and its profile is
/// wanted until it is dropped: when a backend is chosen, at a refusal, or with a
/// client that left.
pub(crate) struct Held {
    shared: Arc<Shared>,
    /// What is wanted: the profile and the key's id.
    want: (String, Option<String>),
    /// Counted among the bounded ones, once it gave its `InFlight` place back.
    slot: bool,
    /// Since when a close has let it keep its place.
    grace: Option<Instant>,
    /// The manager was silent already when the hold began.
    came_silent: bool,
    /// The manager's answers before the hold: a later one's refusal binds it.
    answers: u64,
    /// Says for as long as this lives that the request is held.
    waiting: Arc<Waiting>,
}

/// A held request's wait, in the `waiting` gauge from its start and in
/// `switch_wait_seconds` once it is dropped, however the request ends.
pub(crate) struct Wait {
    shared: Arc<Shared>,
    /// The gauge's and the histogram's `model`.
    label: String,
    pub since: Instant,
    /// Cleared for a request that was not held after all.
    observed: bool,
}

impl Wait {
    /// A request refused as one too many was not held: it is not observed.
    pub(crate) fn forget(mut self) {
        self.observed = false;
    }
}

impl Drop for Wait {
    fn drop(&mut self) {
        let seconds = self.observed.then(|| self.since.elapsed().as_secs_f64());
        self.shared.lock().metrics.wait_ended(&self.label, seconds);
    }
}

impl Held {
    fn new(shared: &Arc<Shared>, profile: String, line: &mut RequestLine) -> Held {
        line.waiting.held.store(true, Ordering::SeqCst);
        line.flow.to(Phase::Held, line.model.as_deref(), None);
        let mut table = shared.lock();
        let came_silent = table
            .gate
            .silent(Instant::now(), shared.limits.manager_silence);
        let held = Held {
            shared: shared.clone(),
            want: (profile, line.key.clone()),
            slot: false,
            grace: None,
            came_silent,
            answers: table.gate.answers(),
            waiting: line.waiting.clone(),
        };
        shared.holding.fetch_add(1, Ordering::SeqCst);
        let label = table
            .metrics
            .wait_started(table.answer.as_deref(), line.model.as_deref());
        line.wait = Some(Wait {
            shared: shared.clone(),
            label,
            since: Instant::now(),
            observed: true,
        });
        let new = table.want(&held.want);
        drop(table);
        if new {
            shared.sync_asked.notify_one();
        }
        held
    }

    /// The profile it waits for is another one now.
    fn rewant(&mut self, profile: String) {
        if self.want.0 == profile {
            return;
        }
        let mut table = self.shared.lock();
        let ended = table.unwant(&self.want);
        self.want.0 = profile;
        let new = table.want(&self.want);
        drop(table);
        if ended || new {
            self.shared.sync_asked.notify_one();
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut table = self.shared.lock();
        let ended = table.unwant(&self.want);
        table.held_slots -= usize::from(self.slot);
        drop(table);
        self.shared.holding.fetch_sub(1, Ordering::SeqCst);
        self.waiting.held.store(false, Ordering::SeqCst);
        // The manager keeps a refusal while the want lasts: it is told at once,
        // before a client that asks again keeps it alive.
        if ended {
            self.shared.sync_asked.notify_one();
        }
    }
}

/// Waits while a request for `model` is held. It returns once the request has a
/// place and there is something to choose (or to refuse as the choice does): `None`.
/// Otherwise it returns the refusal that ends the hold. The longest wait counts from
/// the request's arrival, however often it is held.
pub(crate) async fn wait(
    shared: &Arc<Shared>,
    line: &mut RequestLine,
    model: &str,
    place: &mut Option<OwnedSemaphorePermit>,
    held: &mut Option<Held>,
) -> Option<Response<axum::body::Body>> {
    let limits = shared.limits;
    loop {
        // Subscribed before the judgement, so that no change is missed.
        let mut changes = shared.changed.subscribe();
        let now = Instant::now();
        let stance = shared.stance(model);
        let figures = shared.lock().gate.figures(&limits);
        let end = line.started + figures.wait;
        let Stance::Hold { profile, closed } = stance else {
            if place.is_none() {
                // Let go: a place again, at the back of the queue's order, with no
                // ticket and no queue wait.
                let next = shared.places.clone().acquire_owned();
                match tokio::time::timeout_at(end.into(), next).await {
                    Ok(Ok(permit)) => *place = Some(permit),
                    _ => return Some(busy(line, figures.retry_after)),
                }
            }
            return None;
        };
        let hold = held.get_or_insert_with(|| Held::new(shared, profile.clone(), line));
        hold.rewant(profile);
        let (refused, silent, since) = {
            let table = shared.lock();
            (
                table.gate.refusal(&hold.want.0, hold.answers),
                table.gate.silent(now, limits.manager_silence),
                table.gate.since(),
            )
        };
        if let Some((key, retry_after)) = refused {
            return Some(verdict(&key, retry_after));
        }
        let own = line.started + limits.manager_silence;
        if silent && (!hold.came_silent || now >= own) {
            return Some(unavailable(
                "model_unavailable",
                t("gateway-model-unavailable"),
                figures.retry_after,
            ));
        }
        if now >= end {
            return Some(busy(line, figures.retry_after));
        }
        let mut wake = end;
        if let Some(since) = since {
            let mut at = since + limits.manager_silence;
            if hold.came_silent {
                at = at.max(own);
            }
            wake = wake.min(at);
        }
        if place.is_some() {
            let grace = *hold.grace.get_or_insert(now) + figures.close;
            if closed && now < grace {
                wake = wake.min(grace);
            } else {
                if !hold.slot {
                    // A count, so that a lower figure refuses only the next.
                    let mut table = shared.lock();
                    let full = table.held_slots >= figures.held;
                    table.held_slots += usize::from(!full);
                    drop(table);
                    if full {
                        if let Some(wait) = line.wait.take() {
                            wait.forget();
                        }
                        return Some(too_many(figures.retry_after));
                    }
                    hold.slot = true;
                }
                hold.grace = None;
                *place = None;
            }
        }
        // A change or a timer: either way the request is judged again.
        let _ = tokio::time::timeout_at(wake.into(), changes.changed()).await;
    }
}

fn with_retry(mut response: Response<axum::body::Body>, secs: u64) -> Response<axum::body::Body> {
    response
        .headers_mut()
        .insert(RETRY_AFTER, HeaderValue::from(secs));
    response
}

fn unavailable(code: &str, message: String, retry: u64) -> Response<axum::body::Body> {
    let status = StatusCode::SERVICE_UNAVAILABLE;
    with_retry(refusal(status, "unavailable_error", code, message), retry)
}

/// The 503 of a verdict that refuses, by the manager's key.
fn verdict(key: &str, retry: u64) -> Response<axum::body::Body> {
    let (code, message) = match key {
        "engine-failed" => ("engine_failed", t("gateway-engine-failed")),
        "engine-cooling" => ("engine_cooling", t("gateway-engine-cooling")),
        "engine-not-startable" => ("engine_not_startable", t("gateway-engine-not-startable")),
        _ => ("model_unavailable", t("gateway-model-unavailable")),
    };
    unavailable(code, message, retry)
}

fn busy(line: &mut RequestLine, retry: u64) -> Response<axum::body::Body> {
    line.outcome = Some("wait-timeout");
    unavailable("engine_busy", t("gateway-engine-busy"), retry)
}

fn too_many(retry: u64) -> Response<axum::body::Body> {
    let status = StatusCode::TOO_MANY_REQUESTS;
    let message = t("gateway-too-many-waiting");
    with_retry(
        refusal(status, "rate_limit_error", "too_many_waiting", message),
        retry,
    )
}
