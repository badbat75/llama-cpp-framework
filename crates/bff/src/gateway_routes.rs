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
) -> axum::Router {
    let read = move |headers: axum::http::HeaderMap| {
        read(
            connect.clone(),
            timeout,
            sessions.clone(),
            gateway.clone(),
            headers,
        )
    };
    axum::Router::new().route("/api/gateway/routes", axum::routing::get(read))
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
            ObserverError::NotAuthorized | ObserverError::BadFrame => Failure::Other,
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
        /// Listed, routed and the paths (`null` when not said), by name.
        models: HashMap<&'a str, (bool, bool, Value)>,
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
                        let (listed, routed, endpoints) = k.models.get(name)?;
                        Some(json!({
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
                        }))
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
