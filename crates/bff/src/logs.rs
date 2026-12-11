//! LV4: the log screen's two bounded reads (`ARCHITECTURE.md`, "LV: the log
//! screen, read by a small observer service", "The bff: routes, follow,
//! download"): `GET /api/logs/{log}` and `GET /api/logs/{log}/download`, both
//! behind the session, both reading through the observer over its Unix socket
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
//! The failures are the design's: 503 `log-unavailable` when the connect
//! fails or the `done` frame has not arrived within the bound, 403
//! `session-not-administrator` ending the session on the observer's
//! `not-authorized` frame, 502 `client-other` for any other error frame, an
//! unreadable frame or a close before `done`, the observer's detail never in
//! the body. The socket path is a constant ([`crate::OBSERVER_SOCKET`]), the
//! bound a parameter (production [`crate::OBSERVER_TIMEOUT`]).

use crate::session::{self, Sessions};
use crate::Connect;
use axum::extract::Path;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use pai_core::client::pipe::{read_frame, write_frame, FrameError};
use pai_core::client::{ClientError, InstanceInfo};
use pai_core::paths::valid_instance_id;
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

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
const NOT_AUTHORIZED: &str = "not-authorized";

/// The log routes over the observer at `observer`, one request given
/// `observer_timeout` from the connect to the `done` frame, the manager
/// reads of the instance list under `timeout`.
pub(crate) fn routes(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    observer: PathBuf,
    observer_timeout: Duration,
) -> axum::Router {
    let read = {
        let (connect, sessions, observer) = (connect.clone(), sessions.clone(), observer.clone());
        move |Path(rest): Path<String>, headers: HeaderMap| {
            log(
                connect.clone(),
                timeout,
                sessions.clone(),
                observer.clone(),
                observer_timeout,
                rest,
                headers,
            )
        }
    };
    axum::Router::new().route("/api/logs/{*rest}", axum::routing::get(read))
}

/// One request of the two routes: the session gates both and is the user's
/// act, so `current` moves the idle deadline; then the log's name, then the
/// observer, then the answer, the tail or the download.
async fn log(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    observer: PathBuf,
    observer_timeout: Duration,
    rest: String,
    headers: HeaderMap,
) -> Response {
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
                Ok(log) => log,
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
        let observer = observer.clone();
        tokio::task::spawn_blocking(move || {
            converse(&observer, observer_timeout, &request, lines, max_bytes)
        })
    };
    let answer = match tokio::time::timeout(observer_timeout, ask).await {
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
) -> Result<Value, Box<Response>> {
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
    let mut holds_id = false;
    let answer = crate::model_profiles::read_answer(
        sessions,
        session,
        tokio::time::timeout(timeout, ask).await,
        |rows| {
            holds_id = rows.iter().any(|row| row.id == id);
            log_unknown()
        },
    );
    if holds_id {
        Ok(json!({ "instance": id }))
    } else {
        Err(Box::new(answer))
    }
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

/// Why the observer's answer could not be used.
enum ObserverError {
    /// The connect failed, or no `done` frame arrived within the bound.
    Unavailable,
    /// The `not-authorized` frame: the principal left `pai`.
    NotAuthorized,
    /// Any other error frame, an unreadable frame, or a close before `done`.
    BadFrame,
}

/// One request over one connection, the manager pipe's framing: connect, the
/// request, then the frames read until `done`. The whole answer is bounded by
/// `bound`, the connect to `done` alike: a read that runs past it ends the
/// answer as [`ObserverError::Unavailable`], the design's "no `done` frame
/// within the bound". The stream's read timeout bounds the worker itself; the
/// handler's own timeout stands over it, so the answer goes out at the bound
/// whatever the worker does.
///
/// The gathering keeps only what the answer can use (LV4c): no more than
/// `max_lines` lines and, when `max_bytes` is given, no more than `max_bytes`
/// bytes of the download's text, the newest; the oldest end is dropped as
/// newer frames arrive and `dropped` says so.
fn converse(
    path: &std::path::Path,
    bound: Duration,
    request: &Value,
    max_lines: usize,
    max_bytes: Option<usize>,
) -> Result<TailAnswer, ObserverError> {
    let mut stream = UnixStream::connect(path).map_err(|_| ObserverError::Unavailable)?;
    let deadline = Instant::now() + bound;
    write_frame(&mut stream, request.to_string().as_bytes())
        .map_err(|_| ObserverError::Unavailable)?;
    let mut lines: std::collections::VecDeque<LogLine> = std::collections::VecDeque::new();
    // The bytes the kept lines carry in the download's bound, and whether
    // the caps dropped any line (LV4c).
    let mut bytes = 0usize;
    let mut dropped = false;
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
                if frame.get("done").and_then(Value::as_bool) == Some(true) {
                    return Ok(TailAnswer {
                        lines: lines.into(),
                        cursor: frame.get("cursor").cloned().unwrap_or(Value::Null),
                        truncated: frame
                            .get("truncated")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        dropped,
                    });
                }
            }
            // A close before the `done` frame, the 17th connection the
            // observer closes at accept included, or a frame the framing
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

#[cfg(test)]
#[path = "logs_tests.rs"]
mod tests;
