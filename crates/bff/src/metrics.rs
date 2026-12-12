//! M5: the node's metrics routes over the observer (`ARCHITECTURE.md`
//! "Always running, and the node's metrics", "The bff"): `GET
//! /api/node/metrics` and `GET /api/node/metrics/history?range=<r>`, both
//! behind the session, both reading through the observer over its Unix socket
//! with the manager pipe's framing, one request per connection.
//!
//! The Live route is opened with `peeked` (a poll is no sign of a user at the
//! keyboard, the idle deadline does not move) and asks
//! `{"Live": {"principal": <user>}}`: the newest sample in the page's camel
//! case, `{readAt, gpus, ram, ramReason, cpu, cpuReason}`, `readAt` the UTC
//! text of the sample's `time` ([`crate::node::utc_text`]) or `null` before
//! the first sample, a source whose read failed a `null` value beside its
//! reason key, the cards named by `pci` as the page joins them with
//! `/api/node`'s rows. The History route is opened with `current` (choosing a
//! range is the user's act), asks `{"History": {"principal", "range"}}`,
//! `range` one of the five tiers' retentions judged here (another is 400
//! `metrics-bad-range` with the observer untouched), and joins the observer's
//! frames into `{range, step, series: [{name, points}]}`, a bucket whose
//! count is 0 a `null` point, its figures passed through as the observer
//! wrote them.
//!
//! The failures are the design's, as the log routes' (`crate::logs`, LV4):
//! 503 `metrics-unavailable` when the connect fails or the `done` frame has
//! not come within the bound (2 s for Live, 10 s for History, the whole
//! answer alike, frames with no `done` not extending it), 403
//! `session-not-administrator` ending the session on the observer's
//! `not-authorized` frame, 502 `client-other` for any other error frame, an
//! unreadable frame, a close before `done`, or a frame past the gather's cap
//! (16 frames or 8 MiB for History, one frame for Live).
//!
//! On an OS with no observer (Windows: no observer there, LV6 is the bff's
//! own file reader, `ARCHITECTURE.md` M5 "Windows") both routes answer 503
//! `metrics-unavailable` without connecting, the session gate standing.

use crate::session::Sessions;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The bound of the Live answer (ARCHITECTURE.md, M5 "The bff"): the
/// shorter of the router's observer bound and 2 s.
const LIVE_BOUND: Duration = Duration::from_secs(2);

/// The bound of the History answer (ARCHITECTURE.md, M5 "The bff"): the
/// shorter of the router's observer bound and 10 s.
const HISTORY_BOUND: Duration = Duration::from_secs(10);

/// The bounds of the Live and History answers given the router's observer
/// bound, `(min(t, 2 s), min(t, 10 s))`. The blocking thread reading the
/// observer may outlive the answer by up to about the bound.
pub fn bounds(observer_timeout: Duration) -> (Duration, Duration) {
    (
        observer_timeout.min(LIVE_BOUND),
        observer_timeout.min(HISTORY_BOUND),
    )
}

/// The node's metrics routes over the observer at `observer`, each answer
/// given the shorter of `observer_timeout` and the route's own bound
/// ([`observer_routes`] on the OSes the observer serves; the 503 pair where
/// there is none).
pub(crate) fn routes(
    sessions: Arc<Sessions>,
    observer: PathBuf,
    observer_timeout: Duration,
) -> axum::Router {
    #[cfg(unix)]
    {
        let (live_bound, history_bound) = bounds(observer_timeout);
        observer_routes::routes(sessions, observer, live_bound, history_bound)
    }
    #[cfg(not(unix))]
    {
        no_observer_routes::routes(sessions, observer, observer_timeout)
    }
}

/// The served side: the two reads over the observer's Unix socket, the
/// manager pipe's framing and the failure mapping of the log routes
/// (`crate::logs`, LV4), whose worker this module's [`converse`] mirrors.
#[cfg(unix)]
mod observer_routes {
    use crate::session::{self, Sessions};
    use axum::extract::RawQuery;
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use pai_core::client::pipe::{read_frame, write_frame, FrameError};
    use serde_json::{json, Value};
    use std::io::ErrorKind;
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// The frames a Live answer gathers: exactly one. A frame without its
    /// `done` followed by another is the 502 of a frame the answer should
    /// not hold.
    const MAX_LIVE_FRAMES: usize = 1;

    /// The most frames a History answer gathers: 16, the 16th carrying its
    /// `done` whole; a frame past them is the 502 of a frame the answer
    /// should not hold.
    const MAX_HISTORY_FRAMES: usize = 16;

    /// The most frame bytes a gathered answer holds in total: 8 MiB; a frame
    /// past it is the 502 of a frame the answer should not hold, its `done`
    /// included.
    const MAX_GATHER_BYTES: usize = 8 * 1024 * 1024;

    /// The observer's refusal word for a principal that left `pai`; the bff
    /// answers it as every manager refusal, 403 ending the session.
    const NOT_AUTHORIZED: &str = "not-authorized";

    /// The ranges the observer holds (ARCHITECTURE.md, M5 "The wire"): the
    /// tiers' retentions, no free `from`/`to`, so no answer is ever larger
    /// than one tier.
    const RANGES: [&str; 5] = ["1h", "4h", "24h", "7d", "30d"];

    /// The metrics routes over the observer at `observer`, each given its
    /// bound, [`super::bounds`]'s share of the router's observer bound.
    pub(crate) fn routes(
        sessions: Arc<Sessions>,
        observer: PathBuf,
        live_bound: Duration,
        history_bound: Duration,
    ) -> axum::Router {
        let live = {
            let (sessions, observer) = (sessions.clone(), observer.clone());
            move |headers: HeaderMap| {
                live_read(sessions.clone(), observer.clone(), live_bound, headers)
            }
        };
        let history = {
            let (sessions, observer) = (sessions.clone(), observer.clone());
            move |RawQuery(query): RawQuery, headers: HeaderMap| {
                history_read(
                    sessions.clone(),
                    observer.clone(),
                    history_bound,
                    query,
                    headers,
                )
            }
        };
        axum::Router::new()
            .route("/api/node/metrics", axum::routing::get(live))
            .route("/api/node/metrics/history", axum::routing::get(history))
    }

    /// `GET /api/node/metrics`: the newest sample, polled. Opened with
    /// `peeked` (a poll leaves the idle deadline where it was), the observer
    /// asked as the signed-in user.
    async fn live_read(
        sessions: Arc<Sessions>,
        observer: PathBuf,
        bound: Duration,
        headers: HeaderMap,
    ) -> Response {
        let Some((session, identity)) = sessions.peeked(&headers) else {
            return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
        };
        ask_observer(
            &sessions,
            &session,
            &observer,
            bound,
            MAX_LIVE_FRAMES,
            &json!({ "Live": { "principal": identity.user } }),
            live_answer,
        )
        .await
    }

    /// `GET /api/node/metrics/history?range=<r>`: the tier's buckets. Opened
    /// with `current` (choosing a range is the user's act), the range judged
    /// here before the observer is connected, the observer asked as the
    /// signed-in user.
    async fn history_read(
        sessions: Arc<Sessions>,
        observer: PathBuf,
        bound: Duration,
        query: Option<String>,
        headers: HeaderMap,
    ) -> Response {
        let Some((session, identity)) = sessions.current(&headers) else {
            return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
        };
        let Some(range) = range_of(query.as_deref()) else {
            return session::error(StatusCode::BAD_REQUEST, "metrics-bad-range", &[]);
        };
        ask_observer(
            &sessions,
            &session,
            &observer,
            bound,
            MAX_HISTORY_FRAMES,
            &json!({ "History": { "principal": identity.user, "range": range } }),
            |frames| history_answer(range, frames),
        )
        .await
    }

    /// The `range` of the query: the one `range=` pair's value, when there is
    /// exactly one and it is one of the five tiers' retentions. The raw query
    /// is matched as it came (as the download's `discard` is,
    /// [`crate::downloads`]): no percent-decoding, so `1h%20` is no `1h`.
    fn range_of(query: Option<&str>) -> Option<&'static str> {
        let mut found: Option<&str> = None;
        for pair in query?.split('&') {
            if let Some(value) = pair.strip_prefix("range=") {
                if found.is_some() {
                    return None;
                }
                found = Some(value);
            }
        }
        let value = found?;
        RANGES.iter().copied().find(|range| *range == value)
    }

    /// One request to the observer and the failure mapping the design fixes:
    /// the frames of a whole answer to `answer`, a refusal of the signed-in
    /// user 403 ending the session, any other broken frame 502, a failed
    /// connect or a late `done` frame 503.
    async fn ask_observer(
        sessions: &Sessions,
        session: &str,
        observer: &Path,
        bound: Duration,
        max_frames: usize,
        request: &Value,
        answer: impl FnOnce(&[Value]) -> Response,
    ) -> Response {
        let work = {
            let (path, request) = (observer.to_path_buf(), request.clone());
            tokio::task::spawn_blocking(move || converse(&path, bound, max_frames, &request))
        };
        match tokio::time::timeout(bound, work).await {
            Ok(Ok(Ok(frames))) => answer(&frames),
            Ok(Ok(Err(ObserverError::NotAuthorized))) => {
                crate::model_profiles::not_administrator(sessions, session)
            }
            Ok(Ok(Err(ObserverError::BadFrame))) => bad_frame(),
            _ => session::error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable", &[]),
        }
    }

    /// Why the observer's answer could not be used.
    enum ObserverError {
        /// The connect failed, or no `done` frame arrived within the bound.
        Unavailable,
        /// The `not-authorized` frame: the principal left `pai`.
        NotAuthorized,
        /// Any other error frame, an unreadable frame, or a close before
        /// `done`.
        BadFrame,
    }

    /// One request over one connection, the manager pipe's framing: connect,
    /// the request, then the frames read until the `done` frame, the done
    /// frame included, every frame kept for the route to interpret. The whole
    /// answer is bounded by `bound`, the connect to `done` alike: a read that
    /// runs past it ends the answer as [`ObserverError::Unavailable`], frames
    /// that keep coming with no `done` not extending it (ARCHITECTURE.md, M5
    /// "The bff"). The gather is capped at `max_frames` frames and
    /// [`MAX_GATHER_BYTES`] of frame bytes in total: a frame past either cap
    /// ends the answer as [`ObserverError::BadFrame`], its `done` included.
    /// The framing and the loop are the log routes' (LV4), whose gathering
    /// this drops for the route's own interpretation.
    fn converse(
        path: &Path,
        bound: Duration,
        max_frames: usize,
        request: &Value,
    ) -> Result<Vec<Value>, ObserverError> {
        let mut stream = UnixStream::connect(path).map_err(|_| ObserverError::Unavailable)?;
        let deadline = Instant::now() + bound;
        write_frame(&mut stream, request.to_string().as_bytes())
            .map_err(|_| ObserverError::Unavailable)?;
        let mut frames = Vec::new();
        let mut total = 0usize;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ObserverError::Unavailable);
            }
            stream
                .set_read_timeout(Some(left))
                .map_err(|_| ObserverError::Unavailable)?;
            match read_frame(&mut stream) {
                Ok(Some(body)) => {
                    let frame: Value =
                        serde_json::from_slice(&body).map_err(|_| ObserverError::BadFrame)?;
                    if let Some(key) = frame.get("error").and_then(Value::as_str) {
                        return Err(if key == NOT_AUTHORIZED {
                            ObserverError::NotAuthorized
                        } else {
                            ObserverError::BadFrame
                        });
                    }
                    // The gather's caps: a frame past either cap is the 502
                    // of a frame the answer should not hold.
                    if frames.len() >= max_frames || total + body.len() > MAX_GATHER_BYTES {
                        return Err(ObserverError::BadFrame);
                    }
                    let done = frame.get("done").and_then(Value::as_bool) == Some(true);
                    total += body.len();
                    frames.push(frame);
                    if done {
                        return Ok(frames);
                    }
                }
                // A close before the `done` frame, or a frame the framing
                // cannot read: the answer is not whole.
                Ok(None) => return Err(ObserverError::BadFrame),
                Err(FrameError::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    return Err(ObserverError::Unavailable)
                }
                Err(_) => return Err(ObserverError::BadFrame),
            }
        }
    }

    /// The Live answer: the newest sample in the page's camel case. A frame
    /// without its `sample`, or a `sample` neither null nor an object, is the
    /// 502 of a frame the answer should not hold.
    fn live_answer(frames: &[Value]) -> Response {
        let Some(sample) = frames
            .last()
            .and_then(|frame| frame.get("sample"))
            .filter(|sample| sample.is_null() || sample.is_object())
        else {
            return bad_frame();
        };
        axum::Json(live_body(sample)).into_response()
    }

    /// The sample's figures in the page's camel case, or all null and an
    /// empty list before the first sample.
    fn live_body(sample: &Value) -> Value {
        if sample.is_null() {
            return json!({
                "readAt": Value::Null,
                "gpus": [],
                "ram": Value::Null,
                "ramReason": Value::Null,
                "cpu": Value::Null,
                "cpuReason": Value::Null,
            });
        }
        let read_at = sample
            .get("time")
            .and_then(Value::as_u64)
            .map(crate::node::utc_text)
            .unwrap_or(Value::Null);
        let gpus = sample
            .get("gpus")
            .and_then(Value::as_array)
            .map(|cards| cards.iter().map(gpu_body).collect::<Vec<_>>())
            .unwrap_or_default();
        let (ram, ram_reason) = source_body(
            sample.get("ram"),
            &[("total_mib", "totalMib"), ("used_mib", "usedMib")],
        );
        let (cpu, cpu_reason) =
            source_body(sample.get("cpu"), &[("busy_permille", "busyPermille")]);
        json!({
            "readAt": read_at,
            "gpus": gpus,
            "ram": ram,
            "ramReason": ram_reason,
            "cpu": cpu,
            "cpuReason": cpu_reason,
        })
    }

    /// One card: its figures in the page's camel case, or its reason key as
    /// the observer answered it.
    fn gpu_body(card: &Value) -> Value {
        let pci = card.get("pci").cloned().unwrap_or(Value::Null);
        match card.get("reason").and_then(Value::as_str) {
            Some(reason) => json!({ "pci": pci, "reason": reason }),
            None => json!({
                "pci": pci,
                "totalMib": card.get("total_mib").cloned().unwrap_or(Value::Null),
                "usedMib": card.get("used_mib").cloned().unwrap_or(Value::Null),
            }),
        }
    }

    /// One source of the sample (RAM or CPU): a `reason` key the value `null`
    /// and the reason beside it, else its figures in the page's camel case
    /// (`keys` pairing the observer's snake_case names with the page's).
    fn source_body(source: Option<&Value>, keys: &[(&str, &str)]) -> (Value, Value) {
        let Some(source) = source.filter(|source| source.is_object()) else {
            return (Value::Null, Value::Null);
        };
        if let Some(reason) = source.get("reason").and_then(Value::as_str) {
            return (Value::Null, json!(reason));
        }
        let mut body = serde_json::Map::new();
        for &(snake, camel) in keys {
            body.insert(
                camel.to_string(),
                source.get(snake).cloned().unwrap_or(Value::Null),
            );
        }
        (Value::Object(body), Value::Null)
    }

    /// The History answer: the frames' series joined in arrival order (each
    /// series whole in one frame as the observer sends them), a bucket whose
    /// count is 0 a `null` point and its figures passed through as the
    /// observer wrote them (`avg` a number, the others integers,
    /// ARCHITECTURE.md, M5 "The wire"). A frame without its `step` and
    /// `series`, or a series without its `buckets`, is the 502 of a frame the
    /// answer should not hold.
    fn history_answer(range: &str, frames: &[Value]) -> Response {
        let mut series: Vec<(String, Vec<Value>)> = Vec::new();
        let mut step: Option<u64> = None;
        for frame in frames {
            let Some(frame_step) = frame.get("step").and_then(Value::as_u64) else {
                return bad_frame();
            };
            step = Some(frame_step);
            let Some(rows) = frame.get("series").and_then(Value::as_array) else {
                return bad_frame();
            };
            for row in rows {
                let Some(name) = row.get("name").and_then(Value::as_str) else {
                    return bad_frame();
                };
                let Some(buckets) = row.get("buckets").and_then(Value::as_array) else {
                    return bad_frame();
                };
                let mut points = Vec::new();
                for bucket in buckets {
                    let Some(bucket) = bucket.as_array() else {
                        return bad_frame();
                    };
                    if bucket.len() != 5 || !bucket.iter().all(Value::is_number) {
                        return bad_frame();
                    }
                    points.push(if bucket[4].as_u64() == Some(0) {
                        Value::Null
                    } else {
                        json!({
                            "t": bucket[0],
                            "min": bucket[1],
                            "avg": bucket[2],
                            "max": bucket[3],
                        })
                    });
                }
                match series.iter_mut().find(|(seen, _)| seen == name) {
                    Some((_, seen_points)) => seen_points.extend(points),
                    None => series.push((name.to_string(), points)),
                }
            }
        }
        let series = series
            .into_iter()
            .map(|(name, points)| json!({ "name": name, "points": points }))
            .collect::<Vec<_>>();
        axum::Json(json!({ "range": range, "step": step, "series": series })).into_response()
    }

    /// The 502 of a frame the observer's answer should not hold.
    fn bad_frame() -> Response {
        session::error(StatusCode::BAD_GATEWAY, "client-other", &[])
    }
}

/// The side with no observer to serve (Windows: LV6 is the bff's own file
/// reader, ARCHITECTURE.md, M5 "Windows"). Both routes stand behind the
/// session as everywhere else (M5 "The bff": both behind the session), then
/// answer the 503 without connecting.
#[cfg(not(unix))]
mod no_observer_routes {
    use crate::session::{self, Sessions};
    use axum::http::{HeaderMap, StatusCode};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    /// The metrics routes: the session gate and the 503, `peeked` for the
    /// polled route and `current` for the chosen range's, as the served side's.
    pub(crate) fn routes(
        sessions: Arc<Sessions>,
        observer: PathBuf,
        observer_timeout: Duration,
    ) -> axum::Router {
        let _ = (observer, observer_timeout);
        let live = {
            let sessions = sessions.clone();
            move |headers: HeaderMap| {
                let sessions = sessions.clone();
                async move {
                    if sessions.peeked(&headers).is_none() {
                        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
                    }
                    session::error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable", &[])
                }
            }
        };
        let history = {
            let sessions = sessions.clone();
            move |headers: HeaderMap| {
                let sessions = sessions.clone();
                async move {
                    if sessions.current(&headers).is_none() {
                        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
                    }
                    session::error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable", &[])
                }
            }
        };
        axum::Router::new()
            .route("/api/node/metrics", axum::routing::get(live))
            .route("/api/node/metrics/history", axum::routing::get(history))
    }
}
