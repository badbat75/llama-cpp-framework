//! LV4: the log screen's two bounded reads and LV5's live stream
//! (`ARCHITECTURE.md`, "LV: the log screen, read by a small observer
//! service", "The bff: routes, follow, download"): `GET /api/logs/{log}`,
//! `GET /api/logs/{log}/download` and `GET /api/logs/{log}/stream`, all three
//! behind the session, all reading through the observer over its Unix socket
//! with the manager pipe's framing, one request per connection.
//!
//! `{log}` is `instance/{id}`, `gateway`, `manager` or `web`. An instance id
//! is checked against the manager's instance list read as the signed-in user
//! before the observer is connected: an id the list does not hold is 404
//! `log-unknown`, and so is a name that is none of the four. The observer is
//! asked `{"Tail": {"log", "principal", "lines"}}`, the principal the
//! signed-in user, 500 lines for the screen and 10 000 for the download; the
//! frames are read until `done`. The gathering keeps only what the answer can
//! use (LV4c): at most the asked lines, and for the download their 5 MiB
//! bound alike, the oldest end dropped as newer frames arrive, so the observer
//! never decides how much the bff holds. The tail answers those lines in the
//! observer's order with the done frame's cursor and `truncated`, a line's
//! time the UTC text of its whole seconds ([`crate::node::utc_text`]) or
//! `null`; the download is one line per line, `<UTC time> <text>` or the text
//! alone, cut at 10 000 lines and at 5 MiB with a last line saying so,
//! `text/plain` attachment, never cached.
//!
//! On Windows the observer serves no log yet (LV6): the same routes, answer shapes and
//! session rules read an instance's two log files (`llama-server@<id>.log`
//! and `.previous.log`) through [`crate::logs_file`], the read a blocking
//! task under the route's bound; the other logs have no file to read yet and
//! answer the 404 `log-unknown` (ARCHITECTURE.md, LV "Windows").
//!
//! The failures are the design's: 503 `log-unavailable` when the connect
//! fails or the `done` frame has not arrived within the bound, 403
//! `session-not-administrator` ending the session on the observer's
//! `not-authorized` frame, 502 `client-other` for any other error frame, an
//! unreadable frame, a close before `done` or a frame past the gather's cap
//! (16 frames or 8 MiB, LV8a), the observer's detail never in the body. The
//! socket path is a constant ([`crate::OBSERVER_SOCKET`]), the bound a
//! parameter (production [`crate::OBSERVER_TIMEOUT`]).
//!
//! The stream (LV5) is opened with `peeked`, so it never moves the idle
//! deadline, and asked `{"Follow": {"log", "principal", "after"}}`, `after`
//! the request's `Last-Event-ID` (judged by the bff: at most 512 bytes of
//! `[A-Za-z0-9=;_-]`, never leading with a dash, else 400 `log-bad-cursor`
//! with the observer untouched). The observer's FIRST frame is read before
//! the answer: an error frame becomes its status (`not-authorized` 403 ending
//! the session, `log-bad-cursor` 400), a good frame starts the `text/event-
//! stream` answer. In it the frames batch over [`crate::StreamTuning::batch`]
//! into one `lines` event (`id` the batch's last cursor, `data` the tail's
//! line shape), a batch past [`crate::StreamTuning::buffer_lines`] says `gap`
//! ahead of the newest lines, the session is asked `alive` at each batch and
//! each observer `{"heartbeat": true}` frame (an SSE comment when it lives,
//! the end of the stream when it is gone), and the caps hold 4 streams per
//! session and 12 per bff (a fifth and a thirteenth 429 `log-streams-full`
//! before the observer is connected), the session's 4 counted together with
//! the gateway's traffic streams ([`StreamSlots`]). A dropped stream closes its upstream and
//! frees its slot. The stop of the socket the request came in on ends the
//! stream too ([`Stopping`]).

use crate::serve::Stopping;
use crate::session::{self, Sessions};
use crate::{Connect, StreamTuning};
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Extension;
use futures_core::stream::Stream;
use pai_core::client::{ClientError, InstanceInfo};
use pai_core::paths::valid_instance_id;
use serde_json::{json, Value};
use std::convert::Infallible;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tokio::sync::mpsc::{self, Sender};

// The observer's transport (LV4, LV5): the pipe framing and the Unix socket
// the Linux observer listens on. The Windows file reader (LV6) reads the log
// files itself and needs neither.
#[cfg(unix)]
use crate::observer::{self, ObserverError};
#[cfg(unix)]
use pai_core::client::pipe::{read_frame, write_frame, FrameError};
#[cfg(unix)]
use std::io::{ErrorKind, Read};
#[cfg(unix)]
use std::os::unix::net::UnixStream;

/// The lines of the screen's tail, as the design fixes them (ARCHITECTURE.md,
/// LV "The bff: routes, follow, download").
const SCREEN_LINES: usize = 500;

/// The lines the download asks and may hold, whichever cap comes first
/// (ARCHITECTURE.md, LV "The bff: routes, follow, download").
const DOWNLOAD_LINES: usize = 10_000;

/// The most bytes of text a download's body holds, data lines alone: the
/// cut notice rides beside it.
const DOWNLOAD_MAX_BYTES: usize = 5 * 1024 * 1024;

/// The observer's refusal word for a principal that left `pai`; the bff
/// answers it as every manager refusal, 403 ending the session.
#[cfg(unix)]
const NOT_AUTHORIZED: &str = "not-authorized";

/// The observer's refusal word for a cursor it did not give out; on the
/// stream the bff answers it 400, as it answers its own judgement of
/// `Last-Event-ID`.
#[cfg(unix)]
const BAD_CURSOR: &str = "log-bad-cursor";

/// The streams one session may hold, the log's and the gateway's traffic
/// counted together, and those of each kind the bff may hold (ARCHITECTURE.md,
/// LV "The bff: routes, follow, download" and "The live traffic of each
/// path"): a stream past either is 429.
const SESSION_STREAMS: usize = 4;
const BFF_STREAMS: usize = 12;
#[cfg(unix)]
const BFF_TRAFFIC_STREAMS: usize = 8;

/// The frames one stream's queue holds between the reader and the SSE writer:
/// bounded, so a slow browser backs the queue up to the observer's own write,
/// the design's bound on a slow bff.
const QUEUE_FRAMES: usize = 64;

/// How often the reader checks the stream is still wanted and retries a full
/// queue.
const READER_POLL: Duration = Duration::from_millis(50);

/// The most bytes a `Last-Event-ID` may carry, the observer's own bound
/// (ARCHITECTURE.md, LV "The read").
const CURSOR_MAX: usize = 512;

/// The log routes over the observer at `observer`, one request given
/// `observer_timeout` from the connect to the `done` frame (the stream's
/// first frame), the manager reads of the instance list under `timeout`, the
/// stream's frames batched and buffered by `tuning`.
#[cfg(unix)]
pub(crate) fn routes(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    observer: PathBuf,
    observer_timeout: Duration,
    tuning: StreamTuning,
    slots: Arc<StreamSlots>,
) -> axum::Router {
    let read = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        let link = Arc::new(ObserverLink {
            path: observer,
            timeout: observer_timeout,
            slots,
            tuning,
        });
        move |Path(rest): Path<String>,
              stopping: Option<Extension<Stopping>>,
              headers: HeaderMap| {
            log(
                connect.clone(),
                timeout,
                sessions.clone(),
                link.clone(),
                rest,
                stopping.map(|Extension(flag)| flag),
                headers,
            )
        }
    };
    axum::Router::new().route("/api/logs/{*rest}", axum::routing::get(read))
}

/// The observer's side of the log routes, shared by the three: where it
/// listens, the bound on one request, the stream's slots and the stream's
/// tunables.
#[cfg(unix)]
struct ObserverLink {
    path: PathBuf,
    timeout: Duration,
    slots: Arc<StreamSlots>,
    tuning: StreamTuning,
}

/// What a stream slot is for: each kind has its own count over the bff.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Log,
    #[cfg(unix)]
    Traffic,
}

/// The stream slots of one router: how many streams each session holds and
/// how many the bff holds of each kind, in memory only (a restart frees them
/// all).
pub(crate) struct StreamSlots {
    state: std::sync::Mutex<SlotState>,
}

#[derive(Default)]
struct SlotState {
    per_session: std::collections::HashMap<String, usize>,
    /// By [`Kind`].
    totals: [usize; 2],
}

impl StreamSlots {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(StreamSlots {
            state: std::sync::Mutex::new(SlotState::default()),
        })
    }

    /// One slot for the session, `None` when either cap is full: the stream
    /// is refused before its upstream is connected.
    pub(crate) fn take(slots: &Arc<Self>, session: &str, kind: Kind) -> Option<StreamPermit> {
        let cap = match kind {
            Kind::Log => BFF_STREAMS,
            #[cfg(unix)]
            Kind::Traffic => BFF_TRAFFIC_STREAMS,
        };
        let mut state = slots.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.totals[kind as usize] >= cap
            || state.per_session.get(session).copied().unwrap_or(0) >= SESSION_STREAMS
        {
            return None;
        }
        *state.per_session.entry(session.to_string()).or_insert(0) += 1;
        state.totals[kind as usize] += 1;
        Some(StreamPermit {
            slots: slots.clone(),
            kind,
            session: session.to_string(),
            held: true,
        })
    }
}

/// One held stream slot, dropped with the stream, which frees it.
pub(crate) struct StreamPermit {
    slots: Arc<StreamSlots>,
    kind: Kind,
    session: String,
    /// False once the slot was given back, so `Drop` does not give it a
    /// second time.
    held: bool,
}

impl Drop for StreamPermit {
    fn drop(&mut self) {
        if !self.held {
            return;
        }
        self.held = false;
        let mut state = self.slots.state.lock().unwrap_or_else(|e| e.into_inner());
        let total = &mut state.totals[self.kind as usize];
        *total = total.saturating_sub(1);
        if let Some(used) = state.per_session.get_mut(&self.session) {
            *used = used.saturating_sub(1);
            if *used == 0 {
                state.per_session.remove(&self.session);
            }
        }
    }
}

/// One request of the three routes: the tail and the download gate on
/// `current` (opening the screen or switching log is the user's act), the
/// stream on `peeked` (a stream is no sign of a user at the keyboard); then
/// the log's name, then the observer, then the answer, the tail, the download
/// or the stream.
#[cfg(unix)]
async fn log(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    link: Arc<ObserverLink>,
    rest: String,
    stopping: Option<Stopping>,
    headers: HeaderMap,
) -> Response {
    if let Some(name) = rest.strip_suffix("/stream") {
        return stream_log(
            &connect, timeout, &sessions, &link, name, stopping, &headers,
        )
        .await;
    }
    let Some((session, identity)) = sessions.current(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let (name, download) = match rest.strip_suffix("/download") {
        Some(log) => (log, true),
        None => (rest.as_str(), false),
    };
    // The log the route names. An instance id is checked against the list
    // read as the signed-in user before the observer is connected; an id the
    // list does not hold, and a name that is none of the four, is 404 with
    // the observer untouched.
    let log = match name {
        "manager" => json!("manager"),
        "web" => json!("web"),
        "gateway" => json!("gateway"),
        _ => {
            let Some(id) = name.strip_prefix("instance/") else {
                return log_unknown();
            };
            if !valid_instance_id(id) {
                return log_unknown();
            }
            match listed(&connect, timeout, &sessions, &session, &identity.user, id).await {
                Ok(_) => json!({ "instance": id }),
                Err(failure) => return *failure,
            }
        }
    };
    // One request per connection, the framing the manager pipe speaks, the
    // whole answer bounded: no `done` frame within the bound is
    // `log-unavailable`, as a failed connect is.
    let lines = if download {
        DOWNLOAD_LINES
    } else {
        SCREEN_LINES
    };
    // The answer may hold no more than the route answers: the asked lines,
    // and for the download their byte bound too; the gathering itself keeps
    // to that (LV4c).
    let max_bytes = download.then_some(DOWNLOAD_MAX_BYTES);
    let request = json!({
        "Tail": { "log": log, "principal": identity.user, "lines": lines },
    });
    let ask = {
        let path = link.path.clone();
        let timeout = link.timeout;
        tokio::task::spawn_blocking(move || converse(&path, timeout, &request, lines, max_bytes))
    };
    let answer = match tokio::time::timeout(link.timeout, ask).await {
        Ok(Ok(Ok(answer))) => answer,
        Ok(Ok(Err(ObserverError::NotAuthorized))) => {
            return crate::model_profiles::not_administrator(&sessions, &session);
        }
        Ok(Ok(Err(ObserverError::BadFrame))) => {
            return session::error(StatusCode::BAD_GATEWAY, "client-other", &[]);
        }
        _ => return session::error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable", &[]),
    };
    if download {
        download_answer(&answer, name)
    } else {
        tail_answer(&answer)
    }
}

/// The 404 of a name that is none of the four logs, and of an instance id the
/// list does not hold.
fn log_unknown() -> Response {
    session::error(StatusCode::NOT_FOUND, "log-unknown", &[])
}

/// The instance id against the manager's instance list, read as the signed-in
/// user (`Instances`, the read `GET /api/instances` makes, on a client that
/// vouches for them), under the read's bound. The failures are the reads'
/// ([`crate::model_profiles::read_answer`]): a refusal of the signed-in user
/// 403 ending the session, an unreachable or late manager 503, anything else
/// 502. An id the list does not hold answers the 404 `log-unknown` in the
/// `Err`, as a failed read answers its failure there: either way the route
/// answers the response and the observer is never asked.
async fn listed(
    connect: &Connect,
    timeout: Duration,
    sessions: &Arc<Sessions>,
    session: &str,
    user: &str,
    id: &str,
) -> Result<String, Box<Response>> {
    let ask = {
        let connect = connect.clone();
        let user = user.to_string();
        tokio::task::spawn_blocking(move || -> Result<Vec<InstanceInfo>, ClientError> {
            connect(Some(user.as_str()))?.instances()
        })
    };
    // The closure runs only when the read succeeded: it sets the flag from the
    // list and answers the 404 for an id the list does not hold. A failed read
    // answers its failure instead, so the `Err` carries the response the route
    // sends either way.
    let mut engine = None;
    let answer = crate::model_profiles::read_answer(
        sessions,
        session,
        tokio::time::timeout(timeout, ask).await,
        |rows| {
            engine = rows
                .into_iter()
                .find(|row| row.id == id)
                .map(|row| row.engine);
            log_unknown()
        },
    );
    engine.ok_or_else(|| Box::new(answer))
}

// ── LV5: the live stream ─────────────────────────────────────────────────

/// `GET /api/logs/{log}/stream`: the SSE stream (LV5). Opened with `peeked`
/// (a stream is no sign of a user at the keyboard, the idle deadline does not
/// move), the log resolved as the tail's, the `Last-Event-ID` judged here,
/// the caps taken before the observer is connected, and the observer's FIRST
/// frame read before the answer: an error frame becomes its status, a good
/// frame starts the stream.
#[cfg(unix)]
async fn stream_log(
    connect: &Connect,
    timeout: Duration,
    sessions: &Arc<Sessions>,
    link: &ObserverLink,
    name: &str,
    stopping: Option<Stopping>,
    headers: &HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.peeked(headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    // The log, as the tail resolves it: an instance id is checked against the
    // list read as the signed-in user before the observer is connected.
    let log = match name {
        "manager" => json!("manager"),
        "web" => json!("web"),
        "gateway" => json!("gateway"),
        _ => {
            let Some(id) = name.strip_prefix("instance/") else {
                return log_unknown();
            };
            if !valid_instance_id(id) {
                return log_unknown();
            }
            match listed(connect, timeout, sessions, &session, &identity.user, id).await {
                Ok(_) => json!({ "instance": id }),
                Err(failure) => return *failure,
            }
        }
    };
    // The resume cursor, judged here: the observer is not connected for one
    // journalctl could not have given.
    let after = match last_event_id(headers) {
        Ok(after) => after,
        Err(()) => return session::error(StatusCode::BAD_REQUEST, "log-bad-cursor", &[]),
    };
    // The caps, before any upstream connect: the refused stream touches
    // nothing.
    let Some(permit) = StreamSlots::take(&link.slots, &session, Kind::Log) else {
        return session::error(StatusCode::TOO_MANY_REQUESTS, "log-streams-full", &[]);
    };
    let request = json!({
        "Follow": { "log": log, "principal": identity.user, "after": after },
    });
    let (tx, mut rx) = mpsc::channel(QUEUE_FRAMES);
    // The reader runs for the stream's life; the handle is not awaited, the
    // reader ends with the queue's receiver.
    let _ask = {
        let path = link.path.clone();
        let bound = link.timeout;
        tokio::task::spawn_blocking(move || follow_reader(&path, bound, &request, tx))
    };
    // The observer's first frame, before the answer: the bound on it is the
    // route's, as on the tail's first frame.
    let first = match tokio::time::timeout(link.timeout, rx.recv()).await {
        Ok(Some(frame)) => frame,
        _ => return session::error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable", &[]),
    };
    let first = match first {
        ObserverFrame::Refused(key) if key == NOT_AUTHORIZED => {
            return crate::model_profiles::not_administrator(sessions, &session);
        }
        ObserverFrame::Refused(key) if key == BAD_CURSOR => {
            return session::error(StatusCode::BAD_REQUEST, "log-bad-cursor", &[]);
        }
        ObserverFrame::Refused(_) | ObserverFrame::Unreadable => {
            return session::error(StatusCode::BAD_GATEWAY, "client-other", &[]);
        }
        ObserverFrame::Failed => {
            return session::error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable", &[]);
        }
        frame => frame,
    };
    let stream = SseStream {
        rx,
        sessions: sessions.clone(),
        session,
        tuning: link.tuning.clone(),
        permit: Some(permit),
        pending: Some(first),
        batch: Vec::new(),
        cursor: None,
        gap: false,
        deadline: None,
        sleep: None,
        heartbeat: false,
        done: false,
        stopped: Stopping::raised(stopping),
    };
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        axum::body::Body::from_stream(stream),
    )
        .into_response()
}

/// The `Last-Event-ID` of a stream request as the observer's `after`: `None`
/// for a fresh stream (no header, or an empty one), the cursor otherwise. A
/// cursor journalctl could not have given is refused here, the observer
/// untouched: over [`CURSOR_MAX`] bytes, off its charset `[A-Za-z0-9=;_-]`,
/// or leading with a dash, which a journal cursor never does.
fn last_event_id(headers: &HeaderMap) -> Result<Option<String>, ()> {
    let Some(cursor) = headers
        .get("Last-Event-ID")
        .and_then(|value| value.to_str().ok())
        .filter(|cursor| !cursor.is_empty())
    else {
        return Ok(None);
    };
    let valid = cursor.len() <= CURSOR_MAX
        && !cursor.starts_with('-')
        && cursor
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'=' | b';' | b'_' | b'-'));
    if valid {
        Ok(Some(cursor.to_string()))
    } else {
        Err(())
    }
}

/// One frame of the follow, as the SSE writer uses it.
enum ObserverFrame {
    /// Lines in the observer's order with the frame's cursor.
    Lines(Vec<LogLine>, Value),
    /// The Windows file reader's restart (LV6): the current file is not the
    /// one the cursor names (a new run, or a shrunk file) and the lines were
    /// read from offset 0; the batch says `restarted` ahead of them (see
    /// `absorb`).
    #[cfg(windows)]
    Restarted(Vec<LogLine>, Value),
    /// The Windows file reader skipped an over-cap partial line (LV6c): the
    /// cursor moved past it, so those bytes were never read; the stream says
    /// `gap`, its event of lines the client never saw (see `absorb`).
    #[cfg(windows)]
    Gap,
    /// The heartbeat, every 15 s: the observer's frame, or the Windows
    /// reader's on a quiet file (LV6).
    Heartbeat,
    /// A refusal: the observer's error key.
    #[cfg(unix)]
    Refused(String),
    /// A frame the framing or the shape cannot use, or a close of the
    /// connection: the stream ends (the first frame answers 502
    /// `client-other`).
    #[cfg(unix)]
    Unreadable,
    /// The connect, the write or the read failed: the first frame answers 503
    /// `log-unavailable`, mid-stream the stream ends.
    Failed,
}

/// One frame's body as the follow answers it: a refusal, a heartbeat, or
/// lines with the frame's cursor.
#[cfg(unix)]
fn parse_frame(body: &[u8]) -> ObserverFrame {
    let Ok(frame) = serde_json::from_slice::<Value>(body) else {
        return ObserverFrame::Unreadable;
    };
    if let Some(key) = frame.get("error").and_then(Value::as_str) {
        return ObserverFrame::Refused(key.to_string());
    }
    if frame.get("heartbeat").and_then(Value::as_bool) == Some(true) {
        return ObserverFrame::Heartbeat;
    }
    let Some(rows) = frame.get("lines").and_then(Value::as_array) else {
        return ObserverFrame::Unreadable;
    };
    let mut lines = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(text) = row.get("text").and_then(Value::as_str) else {
            return ObserverFrame::Unreadable;
        };
        lines.push(LogLine {
            text: text.to_string(),
            time: row.get("time").and_then(Value::as_u64),
        });
    }
    ObserverFrame::Lines(lines, frame.get("cursor").cloned().unwrap_or(Value::Null))
}

/// The reader of one follow connection: the frames parsed and pushed into the
/// stream's queue. A frame the queue is full of waits here: the observer
/// blocks on its own write, the design's bound on a slow bff.
#[cfg(unix)]
fn follow_reader(
    path: &std::path::Path,
    bound: Duration,
    request: &Value,
    tx: Sender<ObserverFrame>,
) {
    let end = read_frames(
        path,
        bound,
        request,
        || !tx.is_closed(),
        |body| {
            let mut frame = parse_frame(&body);
            loop {
                match tx.try_send(frame) {
                    Ok(()) => return true,
                    Err(mpsc::error::TrySendError::Full(full)) => {
                        frame = full;
                        std::thread::sleep(READER_POLL);
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => return false,
                }
            }
        },
    );
    match end {
        Some(Broken::Failed) => terminal(&tx, ObserverFrame::Failed),
        Some(Broken::Unreadable) => terminal(&tx, ObserverFrame::Unreadable),
        None => {}
    }
}

/// Why a followed connection gave no more frames.
#[cfg(unix)]
pub(crate) enum Broken {
    /// The connect, the write or the read failed, or a bound passed.
    Failed,
    /// A frame the framing cannot read, or a close of the connection.
    Unreadable,
}

/// One followed connection: connect, the request, then each frame's body
/// handed to `keep`. The first frame is bounded by `bound`, the connect to the
/// first frame (the design's "Where and how long" on the follow's answer);
/// after it the reader runs until `wanted` or `keep` says no (`None`) or the
/// other side closes, polling every [`READER_POLL`] so a dropped stream closes
/// its upstream.
#[cfg(unix)]
pub(crate) fn read_frames(
    path: &std::path::Path,
    bound: Duration,
    request: &Value,
    wanted: impl Fn() -> bool,
    mut keep: impl FnMut(Vec<u8>) -> bool,
) -> Option<Broken> {
    let mut stream = match UnixStream::connect(path) {
        Ok(stream) => stream,
        Err(_) => return Some(Broken::Failed),
    };
    if write_frame(&mut stream, request.to_string().as_bytes()).is_err() {
        return Some(Broken::Failed);
    }
    let deadline = Instant::now() + bound;
    let mut first = true;
    loop {
        // Wait for the frame's FIRST byte under the short poll, checking the
        // stream is still wanted between polls and keeping the first frame's
        // bound; the byte is held, so a timeout cannot lose it.
        let mut lead = [0u8; 1];
        loop {
            if !wanted() {
                return None;
            }
            if stream.set_read_timeout(Some(READER_POLL)).is_err() {
                return Some(Broken::Failed);
            }
            match stream.read(&mut lead) {
                // A close before the frame starts: the stream ends, the first
                // frame answers 502.
                Ok(0) => return Some(Broken::Unreadable),
                // The buffer holds one byte, so this is the frame's first byte.
                Ok(_) => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    if first && Instant::now() >= deadline {
                        return Some(Broken::Failed);
                    }
                }
                Err(_) => return Some(Broken::Unreadable),
            }
        }
        // The first byte is in hand: read the rest of the frame under the
        // stream's bound, so a frame arriving in pieces is read whole.
        if stream.set_read_timeout(Some(bound)).is_err() {
            return Some(Broken::Failed);
        }
        let mut reader = Prepending {
            prefix: &lead,
            at: 0,
            stream: &mut stream,
        };
        match read_frame(&mut reader) {
            Ok(Some(body)) => {
                if !keep(body) {
                    return None;
                }
                first = false;
            }
            // The rest of the frame did not arrive within the bound, or the
            // frame cannot be read: the stream ends.
            Ok(None) => return Some(Broken::Unreadable),
            Err(FrameError::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                return Some(Broken::Failed);
            }
            Err(_) => return Some(Broken::Unreadable),
        }
    }
}

/// A reader over the frame's lead byte and the stream: the follow reader holds
/// the first byte it read under the short poll and hands it, ahead of the
/// stream, to [`read_frame`], which reads the rest of the frame under the long
/// bound, so a timeout inside the frame cannot lose the lead byte.
#[cfg(unix)]
struct Prepending<'a> {
    prefix: &'a [u8],
    at: usize,
    stream: &'a mut UnixStream,
}

#[cfg(unix)]
impl Read for Prepending<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at < self.prefix.len() {
            let n = (self.prefix.len() - self.at).min(buf.len());
            buf[..n].copy_from_slice(&self.prefix[self.at..self.at + n]);
            self.at += n;
            return Ok(n);
        }
        self.stream.read(buf)
    }
}

/// The frame that ends the reader's work; a full queue drops it, the receiver
/// drains what is queued and ends with the sender.
#[cfg(unix)]
fn terminal(tx: &Sender<ObserverFrame>, frame: ObserverFrame) {
    let _ = tx.try_send(frame);
}

/// The SSE comment of a heartbeat: a line starting with a colon, the design's
/// "a comment every 15 s".
const HEARTBEAT_CHUNK: &[u8] = b": heartbeat\n\n";

/// The event ahead of the lines of a batch the buffer cut: the oldest lines
/// were dropped. The empty `data` line is what makes an EventSource dispatch
/// it: an event whose data buffer is empty is never dispatched.
const GAP_CHUNK: &[u8] = b"event: gap\ndata: {}\n\n";

/// The event of a restart (LV6, Windows, ARCHITECTURE.md's LV route table):
/// the current file is not the one the cursor names (a new run's file, or a
/// shrunk one) and its lines follow from offset 0, the client's view of the
/// old run disjoint from the new one. Its own event, not a `gap`: the lines
/// after it carry the new cursor. The empty `data` line is what makes an
/// EventSource dispatch it, as [`GAP_CHUNK`]'s is.
#[cfg(windows)]
const RESTARTED_CHUNK: &[u8] = b"event: restarted\ndata: {}\n\n";

/// The SSE body of one stream: the frames of the follow turned into events,
/// batched over the tuning's window, the session asked `alive` at each batch
/// and each heartbeat frame (a gone session ends the stream), the slot held
/// until the stream ends.
struct SseStream {
    rx: mpsc::Receiver<ObserverFrame>,
    sessions: Arc<Sessions>,
    session: String,
    tuning: StreamTuning,
    permit: Option<StreamPermit>,
    /// The frame the route read before the answer, fed to the first batch.
    pending: Option<ObserverFrame>,
    batch: Vec<LogLine>,
    cursor: Option<Value>,
    gap: bool,
    /// The Windows file reader's restart seen during the window (LV6): the
    /// `restarted` event goes ahead of the next batch, and stays until one
    /// goes out, so a restart with no new lines marks the next.
    #[cfg(windows)]
    restarted: bool,
    /// The window the batch gathers in.
    deadline: Option<tokio::time::Instant>,
    /// The window's timer, armed with the deadline and polled across polls:
    /// dropping a [`tokio::time::Sleep`] before it fires cancels its timer,
    /// so the future outlives the poll that armed it.
    sleep: Option<Pin<Box<tokio::time::Sleep>>>,
    /// A heartbeat seen during the window, sent after the batch.
    heartbeat: bool,
    done: bool,
    /// Resolves when the socket the stream goes out on is stopping.
    stopped: Pin<Box<dyn Future<Output = ()> + Send>>,
}

/// What one absorbed frame asks of the stream.
enum Absorbed {
    /// The frame joined the batch.
    Batch,
    /// The frame is a heartbeat of a live session: send its comment.
    Comment,
    /// The frame ends the stream.
    End,
}

impl SseStream {
    fn alive(&self) -> bool {
        self.sessions.alive(&self.session)
    }

    /// Ends the stream: the slot goes with it, the reader with the queue's
    /// receiver.
    fn finish(&mut self) {
        self.done = true;
        self.permit = None;
    }

    fn absorb(&mut self, frame: ObserverFrame) -> Absorbed {
        match frame {
            ObserverFrame::Lines(lines, cursor) => {
                for line in lines {
                    self.push_line(line);
                }
                self.cursor = Some(cursor);
                self.open_window();
                Absorbed::Batch
            }
            // The Windows file reader's restart (LV6): the lines were read
            // from offset 0 of a different (or shrunk) file, so the client's
            // view is disjoint from the new run: the old run's batch and the
            // gap it may have earned are dropped (LV6c), and the batch says
            // `restarted` ahead of the restart's own lines, the stream's own
            // event of a restart (not a `gap`: the restart is the file's, the
            // gap the buffer's). It stays until a batch goes out, so a
            // restart with no new lines marks the next.
            #[cfg(windows)]
            ObserverFrame::Restarted(lines, cursor) => {
                self.batch.clear();
                self.gap = false;
                for line in lines {
                    self.push_line(line);
                }
                self.cursor = Some(cursor);
                self.restarted = true;
                self.open_window();
                Absorbed::Batch
            }
            // The Windows file reader skipped an over-cap partial line
            // (LV6c): the bytes were never read, so the next non-empty batch
            // says `gap`. The frame carries no lines and opens no window.
            #[cfg(windows)]
            ObserverFrame::Gap => {
                self.gap = true;
                Absorbed::Batch
            }
            ObserverFrame::Heartbeat => {
                if self.alive() {
                    Absorbed::Comment
                } else {
                    Absorbed::End
                }
            }
            #[cfg(unix)]
            ObserverFrame::Refused(key) => {
                if key == NOT_AUTHORIZED {
                    self.sessions.end(&self.session);
                }
                Absorbed::End
            }
            #[cfg(unix)]
            ObserverFrame::Unreadable => Absorbed::End,
            ObserverFrame::Failed => Absorbed::End,
        }
    }

    /// One line into the batch: past the buffer the oldest go and the batch
    /// says `gap` when it is sent.
    fn push_line(&mut self, line: LogLine) {
        self.batch.push(line);
        if self.batch.len() > self.tuning.buffer_lines {
            self.gap = true;
            let excess = self.batch.len() - self.tuning.buffer_lines;
            self.batch.drain(..excess);
        }
    }

    /// Arm the batch window when it is not open: the frames join the batch
    /// until the window ends and the batch goes out.
    fn open_window(&mut self) {
        if self.deadline.is_none() {
            let deadline = tokio::time::Instant::now() + self.tuning.batch;
            self.deadline = Some(deadline);
            self.sleep = Some(Box::pin(tokio::time::sleep_until(deadline)));
        }
    }
}

impl Stream for SseStream {
    type Item = Result<Bytes, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            if self.done {
                return Poll::Ready(None);
            }
            // The stop ends the stream as it is: the client resumes from the
            // last cursor it was given.
            if self.stopped.as_mut().poll(cx).is_ready() {
                self.finish();
                return Poll::Ready(None);
            }
            // The heartbeat held during the window goes out before the next
            // batch.
            if self.batch.is_empty() && self.heartbeat {
                self.heartbeat = false;
                if !self.alive() {
                    self.finish();
                    return Poll::Ready(None);
                }
                return Poll::Ready(Some(Ok(Bytes::from_static(HEARTBEAT_CHUNK))));
            }
            // Idle: wait for the frame that opens the next batch, the route's
            // first frame included.
            if self.batch.is_empty() && self.deadline.is_none() {
                let frame = match self.pending.take() {
                    Some(frame) => frame,
                    None => match self.rx.poll_recv(cx) {
                        Poll::Ready(Some(frame)) => frame,
                        Poll::Ready(None) => {
                            self.finish();
                            return Poll::Ready(None);
                        }
                        Poll::Pending => return Poll::Pending,
                    },
                };
                match self.absorb(frame) {
                    Absorbed::Batch => continue,
                    Absorbed::Comment => {
                        return Poll::Ready(Some(Ok(Bytes::from_static(HEARTBEAT_CHUNK))))
                    }
                    Absorbed::End => {
                        self.finish();
                        return Poll::Ready(None);
                    }
                }
            }
            // Gathering: frames join the batch until the window ends.
            if self.deadline.is_some() {
                loop {
                    match self.rx.poll_recv(cx) {
                        Poll::Ready(Some(frame)) => match self.absorb(frame) {
                            Absorbed::Batch => {}
                            Absorbed::Comment => self.heartbeat = true,
                            Absorbed::End => {
                                self.finish();
                                return Poll::Ready(None);
                            }
                        },
                        Poll::Ready(None) => {
                            self.finish();
                            return Poll::Ready(None);
                        }
                        Poll::Pending => break,
                    }
                }
                // The window's timer, armed when the batch opened and kept
                // alive across polls: when it is ready the window is over and
                // the batch goes out below.
                if let Some(sleep) = self.sleep.as_mut() {
                    if sleep.as_mut().poll(cx).is_pending() {
                        return Poll::Pending;
                    }
                }
                self.sleep = None;
                self.deadline = None;
            }
            // A restart that brought no lines still says `restarted`
            // (LV6c): it is sent now, not held for the next batch.
            #[cfg(windows)]
            if self.restarted && self.batch.is_empty() {
                if !self.alive() {
                    self.finish();
                    return Poll::Ready(None);
                }
                self.restarted = false;
                return Poll::Ready(Some(Ok(Bytes::from_static(RESTARTED_CHUNK))));
            }
            // The window is over: the session still alive, the batch goes
            // out, the `restarted` event ahead of it when the file reader saw
            // a restart and the `gap` one when the buffer dropped the oldest.
            if !self.batch.is_empty() {
                if !self.alive() {
                    self.finish();
                    return Poll::Ready(None);
                }
                #[cfg(windows)]
                if self.restarted {
                    self.restarted = false;
                    return Poll::Ready(Some(Ok(Bytes::from_static(RESTARTED_CHUNK))));
                }
                if self.gap {
                    self.gap = false;
                    return Poll::Ready(Some(Ok(Bytes::from_static(GAP_CHUNK))));
                }
                let chunk = lines_chunk(&self.batch, self.cursor.as_ref());
                self.batch.clear();
                self.cursor = None;
                return Poll::Ready(Some(Ok(chunk)));
            }
            self.cursor = None;
        }
    }
}

/// One batch's `lines` event: `id` the batch's last cursor, `data` the tail's
/// line shape, [`crate::node::utc_text`] for each line's moment.
fn lines_chunk(batch: &[LogLine], cursor: Option<&Value>) -> Bytes {
    let mut text = String::from("event: lines\n");
    if let Some(cursor) = cursor.and_then(Value::as_str) {
        text.push_str("id: ");
        text.push_str(cursor);
        text.push('\n');
    }
    let rows = batch
        .iter()
        .map(|line| {
            json!({
                "time": line.time.map(crate::node::utc_text).unwrap_or(Value::Null),
                "text": line.text,
            })
        })
        .collect::<Vec<_>>();
    text.push_str("data: ");
    text.push_str(&json!({ "lines": rows }).to_string());
    text.push_str("\n\n");
    Bytes::from(text)
}

/// One line as the observer answers it: the masked text and the moment, whole
/// seconds since the Unix epoch, `None` when the entry carries none.
struct LogLine {
    text: String,
    time: Option<u64>,
}

/// What a `Tail` answer holds: the lines in the observer's order (the newest
/// the gathering kept, LV4c), the done frame's cursor and `truncated`, and
/// whether the gathering dropped lines to stay inside its caps.
struct TailAnswer {
    lines: Vec<LogLine>,
    cursor: Value,
    truncated: bool,
    dropped: bool,
}

/// One request over one connection, the manager pipe's framing: connect, the
/// request, then the frames read until `done`, the gather loop the shared
/// observer client runs (`crate::observer`, LV8a), with the tail's own
/// gathering as the frame handler. The whole answer is bounded by `bound`,
/// the connect to `done` alike: a read that runs past it ends the answer as
/// [`ObserverError::Unavailable`], the design's "no `done` frame within the
/// bound". The gather is capped as the shared client's is: at most 16 frames
/// and 8 MiB of frame bytes, a frame past either cap ending the answer as
/// [`ObserverError::BadFrame`]. The stream's read timeout bounds the worker
/// itself; the handler's own timeout stands over it, so the answer goes out
/// at the bound whatever the worker does.
///
/// The gathering keeps only what the answer can use (LV4c): no more than
/// `max_lines` lines and, when `max_bytes` is given, no more than `max_bytes`
/// bytes of the download's text, the newest; the oldest end is dropped as
/// newer frames arrive and `dropped` says so.
#[cfg(unix)]
fn converse(
    path: &std::path::Path,
    bound: Duration,
    request: &Value,
    max_lines: usize,
    max_bytes: Option<usize>,
) -> Result<TailAnswer, ObserverError> {
    let mut lines: std::collections::VecDeque<LogLine> = std::collections::VecDeque::new();
    // The bytes the kept lines carry in the download's bound, and whether
    // the caps dropped any line (LV4c).
    let mut bytes = 0usize;
    let mut dropped = false;
    // The done frame's cursor and `truncated`, read when the frame arrives.
    let mut cursor = Value::Null;
    let mut truncated = false;
    observer::converse(path, bound, observer::MAX_FRAMES, request, |frame| {
        let rows = frame
            .get("lines")
            .and_then(Value::as_array)
            .ok_or(ObserverError::BadFrame)?;
        for row in rows {
            let text = row
                .get("text")
                .and_then(Value::as_str)
                .ok_or(ObserverError::BadFrame)?;
            let line = LogLine {
                text: text.to_string(),
                time: row.get("time").and_then(Value::as_u64),
            };
            // What the line carries in the download's byte bound: its
            // text as the file holds it, and the newline after it.
            let cost = max_bytes.map_or(0, |_| download_text(&line).len() + 1);
            lines.push_back(line);
            bytes = bytes.saturating_add(cost);
            // The oldest end goes as newer lines arrive, until the
            // caps hold: the newest `max_lines` lines, and their
            // `max_bytes` bound alike (LV4c).
            while lines.len() > max_lines || max_bytes.is_some_and(|max| bytes > max) {
                let Some(front) = lines.pop_front() else {
                    break;
                };
                bytes = bytes.saturating_sub(download_text(&front).len() + 1);
                dropped = true;
            }
        }
        cursor = frame.get("cursor").cloned().unwrap_or(Value::Null);
        truncated = frame
            .get("truncated")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        Ok(())
    })?;
    Ok(TailAnswer {
        lines: lines.into(),
        cursor,
        truncated,
        dropped,
    })
}

/// The tail's answer: the lines in the observer's order (the newest the
/// gathering kept, LV4c), a line's `time` the UTC text of its whole seconds or
/// `null`, the done frame's `cursor` and `truncated` as they are.
fn tail_answer(answer: &TailAnswer) -> Response {
    let lines = answer
        .lines
        .iter()
        .map(|line| {
            json!({
                "time": line.time.map(crate::node::utc_text).unwrap_or(Value::Null),
                "text": line.text,
            })
        })
        .collect::<Vec<_>>();
    axum::Json(json!({
        "lines": lines,
        "cursor": answer.cursor,
        "truncated": answer.truncated,
    }))
    .into_response()
}

/// The download's answer: the lines one per line, `<UTC time> <text>` or the
/// text alone when the entry carries no time, plain text, an attachment,
/// never cached. The gathering already kept the newest [`DOWNLOAD_LINES`]
/// lines and their [`DOWNLOAD_MAX_BYTES`] bound ([`converse`], LV4c); a last
/// line says so when either cut there, or when the observer's `truncated` did.
fn download_answer(answer: &TailAnswer, name: &str) -> Response {
    // The caps cut lines while gathering, or the observer's own `truncated`:
    // the last line says so, the caps named from the constants themselves so
    // the text cannot drift from them.
    let cut = answer.truncated || answer.dropped;
    let mut body = String::new();
    for line in &answer.lines {
        body.push_str(&download_text(line));
        body.push('\n');
    }
    if cut {
        body.push_str(&pai_core::strings::fill(
            "log-download-cut",
            &[&DOWNLOAD_LINES, &(DOWNLOAD_MAX_BYTES / (1024 * 1024))],
        ));
        body.push('\n');
    }
    // The file names the log, the machine and the moment, in the one shape a
    // file name may hold on every OS the bff runs on: no dashes or colons in
    // the stamp.
    let host = crate::listen::hostname();
    let stamp = utc_stamp();
    let disposition = format!(
        "attachment; filename=\"{}\"",
        download_filename(name, &host, &stamp)
    );
    (
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CONTENT_DISPOSITION, disposition.as_str()),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

/// One line as the download's file holds it: `<UTC time> <text>` when the
/// entry carries a time, the text alone when it does not.
fn download_text(line: &LogLine) -> String {
    match line
        .time
        .and_then(|time| crate::node::utc_text(time).as_str().map(str::to_string))
    {
        Some(stamp) => format!("{stamp} {}", line.text),
        None => line.text.clone(),
    }
}

/// The download's moment as the file name holds it: the same UTC text as the
/// log lines, `2026-12-11T09:14:03Z`, without the dashes and colons a file
/// name may not carry on every OS.
fn utc_stamp() -> String {
    let secs = UNIX_EPOCH.elapsed().map_or(0, |since| since.as_secs());
    match crate::node::utc_text(secs) {
        Value::String(text) => text.replace(['-', ':'], ""),
        _ => String::new(),
    }
}

/// The download's file name, `<log>-<host>-<stamp>.log`, the log's `/` a `-`,
/// the host kept to the bytes a file name may carry on every OS the bff runs
/// on, `[A-Za-z0-9._-]`: any other byte a `-`, per byte, so a two-byte
/// character is two dashes, and `node` when nothing is left.
pub(crate) fn download_filename(name: &str, host: &str, stamp: &str) -> String {
    let safe: String = host
        .bytes()
        .map(|byte| match byte {
            b'.' | b'_' | b'-' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => byte as char,
            _ => '-',
        })
        .collect();
    let safe = if safe.is_empty() {
        "node"
    } else {
        safe.as_str()
    };
    format!("{}-{safe}-{stamp}.log", name.replace('/', "-"))
}

// ── LV6: the Windows file reader ───────────────────────────────────────────

/// How often the Windows reader checks the file for appended bytes (the
/// design: "a size check once a second per stream") and how often it
/// heartbeats on a quiet log, as the observer does (LV2f).
#[cfg(windows)]
const FILE_POLL: Duration = Duration::from_secs(1);
#[cfg(windows)]
const FILE_HEARTBEAT: Duration = Duration::from_secs(15);
/// How long consecutive `NotFound` polls may last before the stream ends
/// with `Failed` (LV6c), instead of waiting on the file forever; a
/// successful read resets the count. The client reconnects and, while the
/// file stays gone, gets a 404 `log-unknown`.
#[cfg(windows)]
const FILE_MISSING_MAX: Duration = Duration::from_secs(5 * 60);

/// The Windows side of the log routes, shared by the three: the bound on one
/// answer, the stream's slots and the stream's tunables (as [`ObserverLink`]
/// is for the observer).
#[cfg(windows)]
struct FileLink {
    bound: Duration,
    slots: Arc<StreamSlots>,
    tuning: StreamTuning,
}

/// The log routes on Windows, where no observer serves: an instance's two log
/// files read by the bff itself ([`crate::logs_file`]), the same routes, the
/// same answer shapes and the same session rules as the observer's (LV4,
/// LV5). The other logs (gateway, manager, web) have no file to read yet and
/// answer the 404 `log-unknown` (ARCHITECTURE.md, LV "Windows"). One answer
/// is bounded by `bound` (the observer's bound on Linux), the manager reads
/// of the instance list under `timeout`, the stream's frames batched and
/// buffered by `tuning`.
#[cfg(windows)]
pub(crate) fn file_routes(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    bound: Duration,
    tuning: StreamTuning,
    slots: Arc<StreamSlots>,
) -> axum::Router {
    let read = {
        let (connect, sessions) = (connect.clone(), sessions.clone());
        let link = Arc::new(FileLink {
            bound,
            slots,
            tuning,
        });
        move |Path(rest): Path<String>,
              stopping: Option<Extension<Stopping>>,
              headers: HeaderMap| {
            let (connect, sessions, link) = (connect.clone(), sessions.clone(), link.clone());
            let stopping = stopping.map(|Extension(flag)| flag);
            async move { log_files(connect, timeout, sessions, link, rest, stopping, headers).await }
        }
    };
    axum::Router::new().route("/api/logs/{*rest}", axum::routing::get(read))
}

/// One request of the Windows log routes: the stream branches on the
/// `/stream` suffix (`peeked`, as the observer's does), the tail and the
/// download gate on `current`, the instance id is checked against the
/// manager's list read as the signed-in user, and the files are read on a
/// blocking task under the link's bound.
#[cfg(windows)]
async fn log_files(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    link: Arc<FileLink>,
    rest: String,
    stopping: Option<Stopping>,
    headers: HeaderMap,
) -> Response {
    if let Some(name) = rest.strip_suffix("/stream") {
        return stream_files(
            &connect, timeout, &sessions, &link, name, stopping, &headers,
        )
        .await;
    }
    let Some((session, identity)) = sessions.current(&headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let (name, download) = match rest.strip_suffix("/download") {
        Some(log) => (log, true),
        None => (rest.as_str(), false),
    };
    let files =
        match instance_files(&connect, timeout, &sessions, &session, &identity.user, name).await {
            Ok(files) => files,
            Err(failure) => return *failure,
        };
    let lines = if download {
        DOWNLOAD_LINES
    } else {
        SCREEN_LINES
    };
    let read = {
        let (previous, current) = files;
        tokio::task::spawn_blocking(move || {
            crate::logs_file::tail(&previous, &current, lines, DOWNLOAD_MAX_BYTES, true)
        })
    };
    let answer = match tokio::time::timeout(link.bound, read).await {
        Ok(Ok(Ok(tail))) => tail,
        Ok(Ok(Err(error))) => return file_error(&error),
        // No answer within the bound, as the observer path's.
        _ => return session::error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable", &[]),
    };
    // The observer's answer shapes: a line's time `null` (a file line carries
    // none), the cursor, `truncated`; the download one line per line with the
    // cut notice when a cap cut.
    let answer = TailAnswer {
        lines: file_lines(answer.lines),
        cursor: Value::String(answer.cursor),
        truncated: answer.truncated,
        dropped: false,
    };
    if download {
        download_answer(&answer, name)
    } else {
        tail_answer(&answer)
    }
}

/// The two log files of an instance: the id checked against the manager's
/// instance list read as the signed-in user, as the observer path's, an id
/// the list does not holding the 404 `log-unknown`. The other log names have
/// no file to read yet and answer the same 404 (ARCHITECTURE.md, LV
/// "Windows").
#[cfg(windows)]
async fn instance_files(
    connect: &Connect,
    timeout: Duration,
    sessions: &Arc<Sessions>,
    session: &str,
    user: &str,
    name: &str,
) -> Result<(PathBuf, PathBuf), Box<Response>> {
    let Some(id) = name.strip_prefix("instance/") else {
        return Err(Box::new(log_unknown()));
    };
    if !valid_instance_id(id) {
        return Err(Box::new(log_unknown()));
    }
    let engine = listed(connect, timeout, sessions, session, user, id).await?;
    let current = instance_log_file(&engine, id).ok_or_else(|| Box::new(log_unknown()))?;
    Ok((previous_log(&current), current))
}

/// Where the previous run's log of `log` is kept (`<stem>.previous.log`), the
/// name the manager moves a non-empty log to before a new run
/// (pai-manager's `windows::previous_log`; the bff cannot reach that crate).
#[cfg(windows)]
fn previous_log(log: &std::path::Path) -> PathBuf {
    let stem = log.file_stem().unwrap_or_default().to_string_lossy();
    log.with_file_name(format!("{stem}.previous.log"))
}

/// The keyed refusal of a file read, as the observer path's errors: the
/// variant gives the status, [`crate::logs_file::LogFileError::key`] the word.
#[cfg(windows)]
fn file_error(error: &crate::logs_file::LogFileError) -> Response {
    let status = match error {
        crate::logs_file::LogFileError::NotFound => StatusCode::NOT_FOUND,
        crate::logs_file::LogFileError::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        crate::logs_file::LogFileError::BadCursor => StatusCode::BAD_REQUEST,
    };
    session::error(status, error.key(), &[])
}

/// `GET /api/logs/instance/{id}/stream` on Windows (LV6): the SSE stream of
/// the instance's current log file, the same shapes and session rules as the
/// observer's (LV5): `peeked`, the `Last-Event-ID` judged here, the caps
/// taken before any file is read, the FIRST follow read before the answer (its
/// error becomes its status). A fresh stream (no `Last-Event-ID`) starts at
/// the file's end: the tail's cursor names it and its line is not shown, as
/// the observer's `-n 0`. The reader checks the file once a second
/// ([`FILE_POLL`]) and heartbeats every [`FILE_HEARTBEAT`] of quiet, as the
/// observer does; a restart of the file ends nothing: its lines follow with
/// the `restarted` event ahead of them (see [`ObserverFrame::Restarted`]), and
/// a file missing for a moment is waited on, not the end of the stream, unless
/// it stays gone for [`FILE_MISSING_MAX`] of consecutive polls (LV6c), when the
/// stream ends with `Failed`.
#[cfg(windows)]
async fn stream_files(
    connect: &Connect,
    timeout: Duration,
    sessions: &Arc<Sessions>,
    link: &FileLink,
    name: &str,
    stopping: Option<Stopping>,
    headers: &HeaderMap,
) -> Response {
    let Some((session, identity)) = sessions.peeked(headers) else {
        return session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let files =
        match instance_files(connect, timeout, sessions, &session, &identity.user, name).await {
            Ok(files) => files,
            Err(failure) => return *failure,
        };
    // The resume cursor, judged here, as the observer path's.
    let after = match last_event_id(headers) {
        Ok(after) => after,
        Err(()) => return session::error(StatusCode::BAD_REQUEST, "log-bad-cursor", &[]),
    };
    // The caps, before any file is read: the refused stream touches nothing.
    let Some(permit) = StreamSlots::take(&link.slots, &session, Kind::Log) else {
        return session::error(StatusCode::TOO_MANY_REQUESTS, "log-streams-full", &[]);
    };
    let (previous, current) = files;
    // The first follow, before the answer, under the route's bound: a fresh
    // stream starts at the file's end (the tail's cursor names it, its line
    // not shown), and the first follow's error becomes its status.
    let first = {
        let (previous, current, after) = (previous, current.clone(), after);
        tokio::time::timeout(
            link.bound,
            tokio::task::spawn_blocking(move || {
                let after = match after {
                    Some(after) => after,
                    None => {
                        crate::logs_file::tail(&previous, &current, 1, DOWNLOAD_MAX_BYTES, true)
                            .map(|tail| tail.cursor)?
                    }
                };
                crate::logs_file::follow(&current, &after, true)
            }),
        )
        .await
    };
    let first = match first {
        Ok(Ok(Ok(followed))) => followed,
        Ok(Ok(Err(error))) => return file_error(&error),
        _ => return session::error(StatusCode::SERVICE_UNAVAILABLE, "log-unavailable", &[]),
    };
    let crate::logs_file::Followed {
        lines,
        cursor,
        restarted,
        gap,
    } = first;
    // The first frame: a restart's lines say `restarted` (see `absorb`).
    let frame = if restarted {
        ObserverFrame::Restarted(file_lines(lines), Value::String(cursor.clone()))
    } else {
        ObserverFrame::Lines(file_lines(lines), Value::String(cursor.clone()))
    };
    let (tx, rx) = mpsc::channel(QUEUE_FRAMES);
    // The reader runs for the stream's life from the first frame's cursor; the
    // handle is not awaited, the reader ends with the queue's receiver.
    let _ask = {
        let (current, cursor) = (current.clone(), cursor);
        tokio::task::spawn_blocking(move || file_reader(&current, cursor, tx))
    };
    let stream = SseStream {
        rx,
        sessions: sessions.clone(),
        session,
        tuning: link.tuning.clone(),
        permit: Some(permit),
        pending: Some(frame),
        batch: Vec::new(),
        cursor: None,
        gap,
        restarted: false,
        deadline: None,
        sleep: None,
        heartbeat: false,
        done: false,
        stopped: Stopping::raised(stopping),
    };
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        axum::body::Body::from_stream(stream),
    )
        .into_response()
}

/// The lines of a file read as the stream's lines: a file line carries no
/// time, so every `time` is `null` ([`crate::node::utc_text`] has none to
/// render).
#[cfg(windows)]
fn file_lines(lines: Vec<String>) -> Vec<LogLine> {
    lines
        .into_iter()
        .map(|text| LogLine { text, time: None })
        .collect()
}

/// The reader of one Windows stream: the current file checked once a second
/// ([`FILE_POLL`]), the appended bytes through [`crate::logs_file::follow`], a
/// heartbeat every [`FILE_HEARTBEAT`] of quiet, until the stream's queue is
/// gone. A read that fails ends the stream, as the observer's close does (the
/// first frame has already answered); a missing file is the one exception: a
/// restart moves it for a moment, so the reader waits and reads it again on
/// the next poll, the new run's lines then arriving as a restart. The wait is
/// bounded (LV6c): a file missing for [`FILE_MISSING_MAX`] of consecutive
/// polls ends the stream with `Failed`, the client reconnecting to a 404
/// `log-unknown` while it stays gone.
#[cfg(windows)]
fn file_reader(current: &std::path::Path, mut cursor: String, tx: Sender<ObserverFrame>) {
    let mut last_heartbeat = Instant::now();
    let mut missing_since: Option<Instant> = None;
    loop {
        if tx.is_closed() {
            return;
        }
        match crate::logs_file::follow(current, &cursor, true) {
            Ok(followed) => {
                cursor = followed.cursor;
                // A successful read ends any streak of missing polls (LV6c).
                missing_since = None;
                // The follow skipped an over-cap partial line (LV6c): those
                // bytes were never read, so the stream says `gap` with the
                // next batch. A gap follow carries no lines; `gap` is read
                // before `lines` is moved into a frame.
                if followed.gap && !push_frame(&tx, ObserverFrame::Gap) {
                    return;
                }
                if !followed.lines.is_empty() || followed.restarted {
                    let frame = if followed.restarted {
                        ObserverFrame::Restarted(
                            file_lines(followed.lines),
                            Value::String(cursor.clone()),
                        )
                    } else {
                        ObserverFrame::Lines(
                            file_lines(followed.lines),
                            Value::String(cursor.clone()),
                        )
                    };
                    if !push_frame(&tx, frame) {
                        return;
                    }
                }
            }
            Err(crate::logs_file::LogFileError::NotFound) => {
                // The file is gone for the moment: wait for the next poll and
                // read it again, as a quiet file. But not forever (LV6c): a
                // streak past FILE_MISSING_MAX ends the stream with Failed,
                // the client reconnecting to a 404 log-unknown while the file
                // stays gone.
                let missing = missing_since.get_or_insert_with(Instant::now);
                if missing.elapsed() > FILE_MISSING_MAX {
                    let _ = tx.try_send(ObserverFrame::Failed);
                    return;
                }
            }
            Err(_) => {
                let _ = tx.try_send(ObserverFrame::Failed);
                return;
            }
        }
        if last_heartbeat.elapsed() >= FILE_HEARTBEAT {
            last_heartbeat = Instant::now();
            if !push_frame(&tx, ObserverFrame::Heartbeat) {
                return;
            }
        }
        std::thread::sleep(FILE_POLL);
    }
}

/// One frame into the queue, a full queue waited on here (as the observer
/// path's reader does): false when the queue is gone.
#[cfg(windows)]
fn push_frame(tx: &Sender<ObserverFrame>, frame: ObserverFrame) -> bool {
    let mut frame = frame;
    loop {
        if tx.is_closed() {
            return false;
        }
        match tx.try_send(frame) {
            Ok(()) => return true,
            Err(mpsc::error::TrySendError::Full(returned)) => {
                frame = returned;
                std::thread::sleep(READER_POLL);
            }
            Err(mpsc::error::TrySendError::Closed(_)) => return false,
        }
    }
}

/// The log file of an instance's service on Windows, by its engine.
#[cfg(any(windows, test))]
fn instance_log_file(engine: &str, id: &str) -> Option<std::path::PathBuf> {
    pai_core::engine::Engine::from_name(engine)
        .and_then(|engine| pai_core::paths::instance_log_of(engine, id))
}

#[cfg(test)]
#[path = "logs_tests.rs"]
mod tests;
