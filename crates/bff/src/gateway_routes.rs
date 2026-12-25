//! GS111b1: `GET /api/gateway/routes`, the gateway's routing synopsis joined
//! with the manager's instances (`ARCHITECTURE.md` "The routing synopsis for
//! the web UI"). A peeked read (a poll leaves the idle deadline where it was):
//! the gateway's admin socket first (`{"read": "routes"}`, the manager pipe's
//! framing), 503 `gateway-unreachable` when it is not there, not in time or
//! `not-ready`, 502 `client-other` for any other error frame or a frame of
//! another shape; then the manager's `instances()` as the bff's own account,
//! failing as `GET /api/instances` does. The answer is
//! `{paths: [{path, endpoints, models: [{name, available, instances}]}]}`.
//! Where no gateway ships (Windows) the route answers 422
//! `gateway-not-installed` behind the session gate.
//!
//! `GET /api/gateway/traffic` is the gateway's live traffic as SSE
//! (`ARCHITECTURE.md`, "The live traffic of each path"): the admin socket is
//! asked `{"read": "traffic"}`, each frame is rebuilt from the fields the page
//! knows and sent as a `traffic` event, the newest only for a slow reader. A
//! peeked session that ends the stream when it is gone, as the stop does; the
//! manager is never asked. Before the stream: 429 `gateway-traffic-full`, 503
//! `gateway-unreachable`, 422 `gateway-traffic-unsupported` (an older
//! gateway), 502 `client-other`; on Windows 422 `gateway-not-installed`.

use crate::logs::StreamSlots;
use crate::session::Sessions;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::Connect;

/// The routes, the socket at `gateway`, the whole read bounded by `timeout`.
pub(crate) fn routes(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    gateway: PathBuf,
    observer: PathBuf,
    slots: Arc<StreamSlots>,
) -> axum::Router {
    let traffic = traffic::route(sessions.clone(), gateway.clone(), slots);
    let holders = crate::gateway_speeds::Holders { observer, timeout };
    let speeds = crate::gateway_speeds::routes(sessions.clone(), holders);
    let read = move |headers: axum::http::HeaderMap| {
        read(
            connect.clone(),
            timeout,
            sessions.clone(),
            gateway.clone(),
            headers,
        )
    };
    axum::Router::new()
        .route("/api/gateway/routes", axum::routing::get(read))
        .route("/api/gateway/traffic", traffic)
        .merge(speeds)
}

#[cfg(not(unix))]
async fn read(
    _connect: Connect,
    _timeout: Duration,
    sessions: Arc<Sessions>,
    _gateway: PathBuf,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::http::StatusCode;
    if sessions.peeked(&headers).is_none() {
        return crate::session::error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    crate::session::error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "gateway-not-installed",
        &[],
    )
}

#[cfg(unix)]
async fn read(
    connect: Connect,
    timeout: Duration,
    sessions: Arc<Sessions>,
    gateway: PathBuf,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use crate::session::error;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use pai_core::client::ClientError;
    if sessions.peeked(&headers).is_none() {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
    let deadline = tokio::time::Instant::now() + timeout;
    let asked = tokio::task::spawn_blocking(move || unix::ask_gateway(&gateway, timeout));
    let synopsis = match tokio::time::timeout_at(deadline, asked).await {
        Ok(Ok(Ok(synopsis))) => synopsis,
        Ok(Ok(Err(unix::Failure::Unreachable))) | Err(_) => {
            return error(StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable", &[]);
        }
        Ok(Ok(Err(unix::Failure::Other))) | Ok(Err(_)) => {
            return error(StatusCode::BAD_GATEWAY, "client-other", &[]);
        }
    };
    let rows = tokio::task::spawn_blocking(move || connect(None)?.instances());
    let rows = match tokio::time::timeout_at(deadline, rows).await {
        Ok(Ok(Ok(rows))) => rows,
        Ok(Ok(Err(ClientError::Unavailable))) | Err(_) => {
            return error(StatusCode::SERVICE_UNAVAILABLE, "client-unavailable", &[]);
        }
        Ok(Ok(Err(ClientError::NotAuthorized))) => {
            return error(StatusCode::BAD_GATEWAY, "client-not-authorized", &[]);
        }
        Ok(Ok(Err(_))) | Ok(Err(_)) => {
            return error(StatusCode::BAD_GATEWAY, "client-other", &[]);
        }
    };
    axum::Json(unix::join(&synopsis, &rows)).into_response()
}

#[cfg(unix)]
mod unix {
    use crate::observer::{converse, ObserverError};
    use pai_core::client::InstanceInfo;
    use pai_core::engine::Engine;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, HashMap};
    use std::path::Path;
    use std::time::Duration;

    pub(super) enum Failure {
        /// No socket, a bound passed, or `not-ready`.
        Unreachable,
        /// Any other error frame, or a frame of another shape.
        Other,
    }

    /// One request, one frame: the synopsis, its shape checked.
    pub(super) fn ask_gateway(path: &Path, bound: Duration) -> Result<Value, Failure> {
        let mut answer = None;
        converse(path, bound, 1, &json!({ "read": "routes" }), |frame| {
            answer = Some(frame);
            Ok(())
        })
        .map_err(|e| match e {
            ObserverError::Unavailable | ObserverError::NotReady => Failure::Unreachable,
            ObserverError::NotAuthorized | ObserverError::LogUnknown | ObserverError::BadFrame => {
                Failure::Other
            }
        })?;
        let frame = answer.ok_or(Failure::Other)?;
        let shaped = frame["paths"].as_array().is_some_and(|paths| {
            paths
                .iter()
                .all(|p| p["path"].is_string() && p["endpoints"].is_array())
        }) && frame["available"].is_array()
            && frame["backends"].is_array();
        if shaped {
            Ok(frame)
        } else {
            Err(Failure::Other)
        }
    }

    /// The synopsis's state word in the instance list's words.
    fn state_word(word: &str) -> Option<&'static str> {
        Some(match word {
            "running" => "active",
            "stopped" => "inactive",
            "starting" => "activating",
            "stopping" => "deactivating",
            "failed" => "failed",
            _ => return None,
        })
    }

    /// One kept row of the gateway: its state word, health and models.
    struct Kept<'a> {
        state: &'static str,
        health: &'a str,
        startable: bool,
        service: String,
        /// Listed, routed, the paths (`null` when not said) and the configuration's
        /// id, when said, by name.
        models: HashMap<&'a str, (bool, bool, Value, Option<&'a str>)>,
    }

    /// A model's `endpoints` as the gateway says them: a list of texts, else `null`.
    fn paths_of(value: &Value) -> Value {
        match value.as_array() {
            Some(paths) if paths.iter().all(Value::is_string) => value.clone(),
            _ => Value::Null,
        }
    }

    /// Whether a member of `row`'s group is up without the start mark or with no
    /// model: a request never stops it, so it starts nothing beside it.
    fn blocked(
        row: &InstanceInfo,
        rows: &[InstanceInfo],
        kept: &HashMap<(&str, &str), Kept>,
    ) -> bool {
        row.group.is_some()
            && rows.iter().any(|other| {
                other.id != row.id
                    && other.group == row.group
                    && kept
                        .get(&(other.engine.as_str(), other.id.as_str()))
                        .is_some_and(|k| {
                            matches!(k.state, "active" | "activating")
                                && (other.gateway_start == Some(false)
                                    || (other.gateway_start == Some(true) && k.models.is_empty()))
                        })
            })
    }

    /// The route's answer: each path of the synopsis with the models of the
    /// rows the manager still lists, by name, their instances llama.cpp rows
    /// first and then the others, each in the manager's row order.
    pub(super) fn join(synopsis: &Value, rows: &[InstanceInfo]) -> Value {
        let mut kept: HashMap<(&str, &str), Kept> = HashMap::new();
        let mut names: BTreeMap<&str, ()> = BTreeMap::new();
        for backend in synopsis["backends"].as_array().into_iter().flatten() {
            let Some((engine, id)) = backend["name"]
                .as_str()
                .and_then(pai_core::gateway_cfg::row_of)
            else {
                continue;
            };
            let Some(state) = backend["state"].as_str().and_then(state_word) else {
                continue;
            };
            if !rows.iter().any(|r| r.id == id && r.engine == engine.name()) {
                continue;
            }
            let mut models = HashMap::new();
            for model in backend["models"].as_array().into_iter().flatten() {
                if let Some(name) = model["name"].as_str() {
                    models.insert(
                        name,
                        (
                            model["listed"].as_bool() == Some(true),
                            model["routed"].as_bool() == Some(true),
                            paths_of(&model["endpoints"]),
                            model["config"].as_str(),
                        ),
                    );
                    names.insert(name, ());
                }
            }
            kept.insert(
                (engine.name(), id),
                Kept {
                    state,
                    health: match backend["health"].as_str() {
                        Some(word @ ("up" | "down")) => word,
                        _ => "unknown",
                    },
                    startable: backend["startable"].as_bool() == Some(true),
                    service: engine.service(id),
                    models,
                },
            );
        }
        let available: Vec<&str> = synopsis["available"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let llama_first = rows
            .iter()
            .filter(|r| r.engine == Engine::LlamaCpp.name())
            .chain(rows.iter().filter(|r| r.engine != Engine::LlamaCpp.name()));
        let ordered: Vec<&InstanceInfo> = llama_first.collect();
        let models: Vec<Value> = names
            .keys()
            .map(|name| {
                let instances: Vec<Value> = ordered
                    .iter()
                    .filter_map(|row| {
                        let k = kept.get(&(row.engine.as_str(), row.id.as_str()))?;
                        let (listed, routed, endpoints, config) = k.models.get(name)?;
                        let mut instance = json!({
                            "id": row.id,
                            "engine": row.engine,
                            "endpoints": endpoints,
                            "service": k.service,
                            "label": row.label,
                            "port": row.port,
                            "state": k.state,
                            "health": k.health,
                            "listed": listed,
                            "routed": routed,
                            "startable": k.startable && !blocked(row, rows, &kept),
                            "switching": crate::switching_value(row.switching.as_ref()),
                        });
                        if let Some(config) = config {
                            instance["config"] = json!(config);
                        }
                        Some(instance)
                    })
                    .collect();
                json!({
                    "name": name,
                    "available": available.contains(name),
                    "instances": instances,
                })
            })
            .collect();
        let paths: Vec<Value> = synopsis["paths"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                json!({
                    "path": p["path"],
                    "endpoints": p["endpoints"],
                    "answeredByGateway": ["/v1/models"],
                    "models": models,
                })
            })
            .collect();
        json!({ "paths": paths })
    }
}

#[cfg(not(unix))]
mod traffic {
    use crate::logs::StreamSlots;
    use crate::session::{error, Sessions};
    use axum::http::{HeaderMap, StatusCode};
    use std::path::PathBuf;
    use std::sync::Arc;

    pub(super) fn route(
        sessions: Arc<Sessions>,
        _gateway: PathBuf,
        _slots: Arc<StreamSlots>,
    ) -> axum::routing::MethodRouter {
        axum::routing::get(move |headers: HeaderMap| async move {
            if sessions.peeked(&headers).is_none() {
                return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
            }
            error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "gateway-not-installed",
                &[],
            )
        })
    }
}

#[cfg(unix)]
mod traffic {
    use crate::logs::{read_frames, Broken, Kind, StreamPermit, StreamSlots};
    use crate::serve::Stopping;
    use crate::session::{error, Sessions};
    use axum::body::{Body, Bytes};
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::Extension;
    use futures_core::stream::Stream;
    use pai_core::gateway_cfg::row_of;
    use serde_json::{json, Map, Value};
    use std::convert::Infallible;
    use std::future::Future;
    use std::path::{Path, PathBuf};
    use std::pin::Pin;
    use std::sync::Arc;
    use std::task::{Context, Poll};
    use std::time::Duration;
    use tokio::sync::{oneshot, watch};

    /// The bound on the gateway's first frame.
    const FIRST_FRAME: Duration = Duration::from_secs(2);

    pub(super) fn route(
        sessions: Arc<Sessions>,
        gateway: PathBuf,
        slots: Arc<StreamSlots>,
    ) -> axum::routing::MethodRouter {
        axum::routing::get(
            move |stopping: Option<Extension<Stopping>>, headers: HeaderMap| {
                open(
                    sessions.clone(),
                    gateway.clone(),
                    slots.clone(),
                    stopping.map(|Extension(flag)| flag),
                    headers,
                )
            },
        )
    }

    async fn open(
        sessions: Arc<Sessions>,
        gateway: PathBuf,
        slots: Arc<StreamSlots>,
        stopping: Option<Stopping>,
        headers: HeaderMap,
    ) -> Response {
        let Some((session, _)) = sessions.peeked(&headers) else {
            return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
        };
        let Some(permit) = StreamSlots::take(&slots, &session, Kind::Traffic) else {
            return error(StatusCode::TOO_MANY_REQUESTS, "gateway-traffic-full", &[]);
        };
        let (first_tx, first_rx) = oneshot::channel();
        let (latest, rx) = watch::channel(None);
        // The reader ends with the stream's receiver.
        let _reader = tokio::task::spawn_blocking(move || reader(&gateway, first_tx, latest));
        let unreachable = (StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable");
        let first = match tokio::time::timeout(FIRST_FRAME, first_rx).await {
            Ok(Ok(first)) => first,
            _ => Err(unreachable),
        };
        let first = match first {
            Ok(chunk) => chunk,
            Err((status, key)) => return error(status, key, &[]),
        };
        let events = Events {
            rx,
            sessions,
            session,
            _permit: permit,
            sent: first,
            pending: true,
        };
        let stream = Unfold {
            next: Some(Box::pin(events.next(Stopping::raised(stopping)))),
        };
        (
            [(header::CONTENT_TYPE, "text/event-stream")],
            Body::from_stream(stream),
        )
            .into_response()
    }

    /// Reads the gateway's frames: the first one judged for the route's
    /// answer, the rest kept newest only, so the gateway never waits on the
    /// browser.
    fn reader(
        path: &Path,
        first: oneshot::Sender<Result<Bytes, (StatusCode, &'static str)>>,
        latest: watch::Sender<Option<Bytes>>,
    ) {
        let mut first = Some(first);
        let end = read_frames(
            path,
            FIRST_FRAME,
            &json!({ "read": "traffic" }),
            || !latest.is_closed(),
            |body| {
                let frame = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
                let event = event(&frame);
                if let Some(first) = first.take() {
                    let answer = event.ok_or(match frame["error"].as_str() {
                        Some("unknown-read") => (
                            StatusCode::UNPROCESSABLE_ENTITY,
                            "gateway-traffic-unsupported",
                        ),
                        Some("traffic-full") => {
                            (StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable")
                        }
                        _ => (StatusCode::BAD_GATEWAY, "client-other"),
                    });
                    let good = answer.is_ok();
                    return first.send(answer).is_ok() && good;
                }
                if frame["heartbeat"].as_bool() == Some(true) {
                    // A change with no newer frame: the stream says so.
                    latest.send_modify(|_| {});
                    true
                } else if let Some(event) = event {
                    latest.send_replace(Some(event));
                    true
                } else {
                    false
                }
            },
        );
        if let (Some(end), Some(first)) = (end, first) {
            let _ = first.send(Err(match end {
                Broken::Failed => (StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable"),
                Broken::Unreadable => (StatusCode::BAD_GATEWAY, "client-other"),
            }));
        }
    }

    /// The `traffic` event of a gateway's frame, rebuilt field by field;
    /// `None` for a frame of another shape.
    fn event(frame: &Value) -> Option<Bytes> {
        let rows: Vec<Value> = frame["traffic"]
            .as_array()?
            .iter()
            .filter_map(row)
            .collect();
        let engines = frame["engines"]
            .as_array()
            .map(|all| all.iter().filter_map(speeds).collect::<Vec<_>>());
        let data = json!({ "traffic": rows, "engines": engines });
        Some(Bytes::from(format!("event: traffic\ndata: {data}\n\n")))
    }

    /// `backend` as `engine` and `id`, both `null` while it is; `None` for an
    /// item that is not an object or a name that does not parse.
    fn backend(from: &Value) -> Option<Map<String, Value>> {
        from.as_object()?;
        let (engine, id) = match &from["backend"] {
            Value::Null => (Value::Null, Value::Null),
            name => {
                let (engine, id) = row_of(name.as_str()?)?;
                (engine.name().into(), id.into())
            }
        };
        let mut out = Map::new();
        out.insert("engine".into(), engine);
        out.insert("id".into(), id);
        Some(out)
    }

    /// Copies each of `fields` that `known` accepts, `null` for any other.
    fn copy(
        out: &mut Map<String, Value>,
        from: &Value,
        fields: &[&str],
        known: fn(&Value) -> Option<Value>,
    ) {
        for field in fields {
            out.insert((*field).into(), known(&from[*field]).unwrap_or(Value::Null));
        }
    }

    fn text(value: &Value) -> Option<Value> {
        value.as_str().map(Value::from)
    }

    fn count(value: &Value) -> Option<Value> {
        value.as_u64().map(Value::from)
    }

    fn rate(value: &Value) -> Option<Value> {
        value
            .as_f64()
            .filter(|r| r.is_finite() && *r >= 0.0)
            .map(Value::from)
    }

    fn row(from: &Value) -> Option<Value> {
        let mut out = backend(from)?;
        copy(&mut out, from, &["path", "model"], text);
        let counts = [
            "queued",
            "receiving",
            "held",
            "reading",
            "working",
            "answering",
            "sent",
            "answered",
        ];
        copy(&mut out, from, &counts, count);
        Some(Value::Object(out))
    }

    fn speeds(from: &Value) -> Option<Value> {
        let mut out = backend(from)?;
        copy(&mut out, from, &["model"], text);
        let rates = [
            "readingRate",
            "answeringRate",
            "lastReadingRate",
            "lastAnsweringRate",
        ];
        copy(&mut out, from, &rates, rate);
        let counts = ["promptRead", "promptTotal", "written"];
        copy(&mut out, from, &counts, count);
        Some(Value::Object(out))
    }

    /// The state of one open stream; its slot goes with it.
    struct Events {
        /// The newest frame's event; told at each frame and heartbeat.
        rx: watch::Receiver<Option<Bytes>>,
        sessions: Arc<Sessions>,
        session: String,
        _permit: StreamPermit,
        /// The last frame's event taken.
        sent: Bytes,
        /// Whether `sent` has still to go out: the one the route read.
        pending: bool,
    }

    type Stopped = Pin<Box<dyn Future<Output = ()> + Send>>;
    type Next = Pin<Box<dyn Future<Output = Option<(Bytes, Events, Stopped)>> + Send>>;

    impl Events {
        /// The next chunk: `None` at the stop, with the gateway's connection
        /// gone, or when the session is.
        async fn next(mut self, mut stopped: Stopped) -> Option<(Bytes, Events, Stopped)> {
            let chunk = if std::mem::take(&mut self.pending) {
                self.sent.clone()
            } else {
                tokio::select! {
                    biased;
                    () = &mut stopped => return None,
                    changed = self.rx.changed() => changed.ok()?,
                }
                let latest = self.rx.borrow_and_update().clone();
                // A heartbeat after a frame not yet taken gives the frame.
                match latest.filter(|frame| frame.as_ptr() != self.sent.as_ptr()) {
                    Some(frame) => {
                        self.sent = frame.clone();
                        frame
                    }
                    None => Bytes::from_static(b": heartbeat\n\n"),
                }
            };
            self.sessions
                .alive(&self.session)
                .then_some((chunk, self, stopped))
        }
    }

    /// [`Events::next`] as a stream.
    struct Unfold {
        next: Option<Next>,
    }

    impl Stream for Unfold {
        type Item = Result<Bytes, Infallible>;

        fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            let Some(next) = self.next.as_mut() else {
                return Poll::Ready(None);
            };
            let Poll::Ready(done) = next.as_mut().poll(cx) else {
                return Poll::Pending;
            };
            match done {
                Some((chunk, events, stopped)) => {
                    self.next = Some(Box::pin(events.next(stopped)));
                    Poll::Ready(Some(Ok(chunk)))
                }
                None => {
                    self.next = None;
                    Poll::Ready(None)
                }
            }
        }
    }
}
