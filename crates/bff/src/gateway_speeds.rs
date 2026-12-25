//! `GET /api/gateway/speeds?range=<r>[&config=<id>][&instance=<id>][&poll=1]`
//! (`ARCHITECTURE.md`, "The history of the engines' speeds, and the live
//! charts", (7) and (11)(e)). The query is judged before anybody is asked.
//! Every range and `GET /api/gateway/speeds/configurations` are the
//! observer's (`Speeds` and `SpeedsList`, one frame each), rebuilt field by
//! field, with the failures of the node's history; on Windows 503
//! `metrics-unavailable`.

use crate::session::{error, Identity, Sessions};
use axum::extract::RawQuery;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use pai_core::ids::is_generated_id;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const RANGES: [&str; 7] = ["5m", "1h", "4h", "24h", "7d", "30d", "1y"];

/// Who holds the figures, and how long an answer is waited for.
#[derive(Clone)]
pub(crate) struct Holders {
    #[cfg_attr(not(unix), allow(dead_code))]
    pub observer: PathBuf,
    #[cfg_attr(not(unix), allow(dead_code))]
    pub timeout: Duration,
}

/// The two routes.
pub(crate) fn routes(sessions: Arc<Sessions>, holders: Holders) -> axum::Router {
    let speeds = {
        let (sessions, holders) = (sessions.clone(), holders.clone());
        move |RawQuery(query): RawQuery, headers: HeaderMap| {
            read(sessions.clone(), holders.clone(), query, headers)
        }
    };
    let configurations = move |headers: HeaderMap| list(sessions.clone(), holders.clone(), headers);
    axum::Router::new()
        .route("/api/gateway/speeds", axum::routing::get(speeds))
        .route(
            "/api/gateway/speeds/configurations",
            axum::routing::get(configurations),
        )
}

async fn list(sessions: Arc<Sessions>, holders: Holders, headers: HeaderMap) -> Response {
    let Some((session, identity)) = sessions.current(&headers) else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    history::list(&sessions, &session, &identity, &holders).await
}

async fn read(
    sessions: Arc<Sessions>,
    holders: Holders,
    query: Option<String>,
    headers: HeaderMap,
) -> Response {
    let Some((session, identity)) =
        crate::metrics::history_session(&sessions, &headers, query.as_deref())
    else {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    };
    let query = query.unwrap_or_default();
    let range = one(&query, "range=")
        .ok()
        .flatten()
        .filter(|range| RANGES.contains(range));
    let Some(range) = range else {
        return error(StatusCode::BAD_REQUEST, "metrics-bad-range", &[]);
    };
    let id = |name| match one(&query, name) {
        Ok(None) => Ok(None),
        Ok(Some(id)) if is_generated_id(id) => Ok(Some(id.to_string())),
        _ => Err(()),
    };
    let (Ok(config), Ok(instance)) = (id("config="), id("instance=")) else {
        return error(StatusCode::BAD_REQUEST, "metrics-bad-series", &[]);
    };
    // The live 5 minutes are of every configuration unless one is named.
    if config.is_none() && range != "5m" {
        return error(StatusCode::BAD_REQUEST, "metrics-bad-series", &[]);
    }
    history::speeds(
        &sessions,
        &session,
        &identity,
        &holders,
        range,
        config.as_deref(),
        instance.as_deref(),
    )
    .await
}

/// On Windows the observer records no speeds yet (`ARCHITECTURE.md`, "The
/// observer on Windows", (5)).
#[cfg(not(unix))]
mod history {
    use super::{error, Holders, Identity, Response, Sessions, StatusCode};

    fn unavailable() -> Response {
        error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable", &[])
    }

    pub(super) async fn speeds(
        _: &Sessions,
        _: &str,
        _: &Identity,
        _: &Holders,
        _: &str,
        _: Option<&str>,
        _: Option<&str>,
    ) -> Response {
        unavailable()
    }

    pub(super) async fn list(_: &Sessions, _: &str, _: &Identity, _: &Holders) -> Response {
        unavailable()
    }
}

/// The observer's answers, rebuilt: only the fields of the wire cross, a frame
/// of another shape is 502.
#[cfg(unix)]
mod history {
    use super::{error, Holders, Identity, Response, Sessions, StatusCode};
    use crate::metrics::observer_routes::ask_observer;
    use axum::response::IntoResponse;
    use serde_json::{json, Map, Value};

    fn other() -> Response {
        error(StatusCode::BAD_GATEWAY, "client-other", &[])
    }

    pub(super) async fn speeds(
        sessions: &Sessions,
        session: &str,
        identity: &Identity,
        holders: &Holders,
        range: &str,
        config: Option<&str>,
        instance: Option<&str>,
    ) -> Response {
        let mut request = json!({"Speeds": {"principal": identity.user, "range": range}});
        if let Some(config) = config {
            request["Speeds"]["config"] = json!(config);
        }
        if let Some(instance) = instance {
            request["Speeds"]["instance"] = json!(instance);
        }
        ask_observer(
            sessions,
            session,
            &holders.observer,
            holders.timeout,
            1,
            &request,
            |frames| {
                let Some(frame) = frames.last() else {
                    return other();
                };
                let (step, start) = (frame["step"].as_u64(), frame["start"].as_u64());
                let of = if range == "5m" {
                    live_configuration
                } else {
                    configuration
                };
                match (step, start, rebuilt(frame, of)) {
                    (Some(step), Some(start), Some(all)) => axum::Json(json!({
                        "range": range, "step": step, "start": start, "configurations": all,
                        "unread": unread(frame),
                    }))
                    .into_response(),
                    _ => other(),
                }
            },
        )
        .await
    }

    pub(super) async fn list(
        sessions: &Sessions,
        session: &str,
        identity: &Identity,
        holders: &Holders,
    ) -> Response {
        ask_observer(
            sessions,
            session,
            &holders.observer,
            holders.timeout,
            1,
            &json!({"SpeedsList": {"principal": identity.user}}),
            |frames| {
                let listed = |one: &Value| {
                    pick(
                        one,
                        &["config", "name", "engine", "instances", "first", "last"],
                    )
                };
                let frame = frames.last();
                match frame.and_then(|frame| Some((frame, rebuilt(frame, listed)?))) {
                    Some((frame, all)) => axum::Json(json!({
                        "configurations": all, "unread": unread(frame),
                    }))
                    .into_response(),
                    None => other(),
                }
            },
        )
        .await
    }

    /// An entry at `5m`: no average and no marks, and who serves it now.
    fn live_configuration(one: &Value) -> Value {
        let mut entry = configuration(one);
        entry["average"] = Value::Null;
        let current = one["current"].as_array().into_iter().flatten();
        entry["current"] = current.filter(|id| id.is_string()).cloned().collect();
        let usage = one["use"]
            .as_str()
            .filter(|u| ["text", "embedding", "rerank"].contains(u));
        entry["use"] = json!(usage);
        entry
    }

    /// The ids of the frame's `unread`; none when it has no list.
    fn unread(frame: &Value) -> Vec<&str> {
        let all = frame["unread"].as_array().into_iter().flatten();
        all.filter_map(Value::as_str).collect()
    }

    /// The frame's `configurations`, each rebuilt by `of`; `None` when there is
    /// no list of objects.
    fn rebuilt(frame: &Value, of: impl Fn(&Value) -> Value) -> Option<Vec<Value>> {
        let all = frame["configurations"].as_array()?;
        all.iter()
            .all(Value::is_object)
            .then(|| all.iter().map(of).collect())
    }

    /// The object `value` with `keys` alone; `null` stays `null`.
    fn pick(value: &Value, keys: &[&str]) -> Value {
        if !value.is_object() {
            return Value::Null;
        }
        let kept: Map<String, Value> = keys
            .iter()
            .map(|key| (key.to_string(), value[*key].clone()))
            .collect();
        Value::Object(kept)
    }

    fn each(value: &Value, keys: &[&str]) -> Value {
        let all = value.as_array().into_iter().flatten();
        all.map(|one| pick(one, keys)).collect()
    }

    /// A mark with its two sides; a side the observer does not send is `null`.
    fn mark(one: &Value) -> Value {
        let mut mark = pick(one, &["t", "instance", "kind", "version"]);
        if mark.is_object() {
            mark["before"] = side(&one["before"]);
            mark["after"] = side(&one["after"]);
        }
        mark
    }

    fn side(one: &Value) -> Value {
        let mut side = pick(one, &["answers"]);
        if side.is_object() {
            for phase in ["prefill", "generation"] {
                side[phase] = pick(&one[phase], &["rate", "context"]);
            }
        }
        side
    }

    fn configuration(one: &Value) -> Value {
        let mut entry = pick(one, &["config", "name", "engine", "instances", "untimed"]);
        let average = |phase: &str| pick(&one["average"][phase], &["rate", "context"]);
        entry["average"] = json!({
            "prefill": average("prefill"),
            "generation": average("generation"),
        });
        for chart in ["prefill", "generation"] {
            entry[chart] = each(&one[chart], &["t", "rate", "context"]);
        }
        let marks = one["marks"].as_array().into_iter().flatten();
        entry["marks"] = marks.map(mark).collect();
        entry
    }
}

/// The value of the one `name` pair of the raw query; an error with two.
fn one<'a>(query: &'a str, name: &str) -> Result<Option<&'a str>, ()> {
    let mut values = query.split('&').filter_map(|pair| pair.strip_prefix(name));
    let first = values.next();
    match values.next() {
        Some(_) => Err(()),
        None => Ok(first),
    }
}
