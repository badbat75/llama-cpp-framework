//! `GET /api/gateway/speeds?range=<r>[&config=<id>][&instance=<id>][&poll=1]`
//! (`ARCHITECTURE.md`, "The history of the engines' speeds, and the live
//! charts", (7)). The query is judged before anybody is asked. At `5m` the
//! gateway's admin socket is asked `{"read": "speeds"}`, the instances of each
//! configuration are added up and the answer is rebuilt field by field: 503
//! `gateway-unreachable`, 422 `gateway-traffic-unsupported` (an older gateway),
//! 502 `client-other`; on Windows 422 `gateway-not-installed`. The other ranges
//! and `GET /api/gateway/speeds/configurations` are the observer's store
//! (`Speeds` and `SpeedsList`, one frame each), rebuilt field by field, with
//! the failures of the node's history; on Windows 503 `metrics-unavailable`.

use crate::session::{error, Identity, Sessions};
use axum::extract::RawQuery;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use pai_core::ids::is_generated_id;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const RANGES: [&str; 7] = ["5m", "1h", "4h", "24h", "7d", "30d", "1y"];

/// What a good query asks for.
#[cfg_attr(not(unix), allow(dead_code))]
struct Asked {
    config: Option<String>,
    instance: Option<String>,
}

/// Who holds the figures, and how long an answer is waited for.
#[derive(Clone)]
pub(crate) struct Holders {
    pub gateway: PathBuf,
    #[cfg_attr(not(unix), allow(dead_code))]
    pub observer: PathBuf,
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
    if range == "5m" {
        let asked = Asked { config, instance };
        return live(holders.gateway, holders.timeout, asked).await;
    }
    let Some(config) = config else {
        return error(StatusCode::BAD_REQUEST, "metrics-bad-series", &[]);
    };
    history::speeds(
        &sessions,
        &session,
        &identity,
        &holders,
        range,
        &config,
        instance.as_deref(),
    )
    .await
}

/// Windows has no observer, so no history.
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
        _: &str,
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
        config: &str,
        instance: Option<&str>,
    ) -> Response {
        let mut request = json!({"Speeds":
            {"principal": identity.user, "range": range, "config": config}});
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
                match (step, start, rebuilt(frame, configuration)) {
                    (Some(step), Some(start), Some(all)) => axum::Json(json!({
                        "range": range, "step": step, "start": start, "configurations": all,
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
                match frames.last().and_then(|frame| rebuilt(frame, listed)) {
                    Some(all) => axum::Json(json!({"configurations": all})).into_response(),
                    None => other(),
                }
            },
        )
        .await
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

#[cfg(not(unix))]
async fn live(_gateway: PathBuf, _timeout: Duration, _asked: Asked) -> Response {
    error(
        StatusCode::UNPROCESSABLE_ENTITY,
        "gateway-not-installed",
        &[],
    )
}

#[cfg(unix)]
async fn live(gateway: PathBuf, timeout: Duration, asked: Asked) -> Response {
    use axum::response::IntoResponse;
    use serde_json::{json, Value};

    let work = tokio::task::spawn_blocking(move || {
        let mut answer = None;
        crate::logs::read_frames(
            &gateway,
            timeout,
            &json!({ "read": "speeds" }),
            || true,
            |body| {
                answer = Some(serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null));
                false
            },
        )
        .map_or(Ok(answer), Err)
    });
    let unreachable = || error(StatusCode::SERVICE_UNAVAILABLE, "gateway-unreachable", &[]);
    let other = || error(StatusCode::BAD_GATEWAY, "client-other", &[]);
    let frame = match tokio::time::timeout(timeout, work).await {
        Ok(Ok(Ok(Some(frame)))) => frame,
        Ok(Ok(Err(crate::logs::Broken::Unreadable))) => return other(),
        _ => return unreachable(),
    };
    match frame["error"].as_str() {
        Some("not-ready") => return unreachable(),
        Some("unknown-read") => {
            return error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "gateway-traffic-unsupported",
                &[],
            )
        }
        Some(_) => return other(),
        None => {}
    }
    match (frame["start"].as_u64(), frame["series"].as_array()) {
        (Some(start), Some(series)) => {
            axum::Json(join::answer(start, series, &asked)).into_response()
        }
        _ => other(),
    }
}

/// The gateway's series, one of each backend and configuration, as one of each
/// configuration.
#[cfg(unix)]
mod join {
    use super::Asked;
    use pai_core::gateway_cfg::row_of;
    use pai_core::ids::is_generated_id;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, BTreeSet};

    const STEP_S: u64 = 5;
    const PLACES: usize = 60;

    /// The tokens and seconds of each place.
    type Line = [Option<(f64, f64)>; PLACES];

    struct Configuration {
        name: String,
        engine: &'static str,
        instances: BTreeSet<String>,
        /// Whether any instance has a point.
        held: bool,
        prefill: Line,
        generation: Line,
    }

    /// Adds the places of `from` that say tokens over a time.
    fn add(line: &mut Line, from: &Value) {
        for (sum, place) in line.iter_mut().zip(from.as_array().into_iter().flatten()) {
            let figure = |name: &str| place[name].as_f64().filter(|n| *n > 0.0);
            if let Some((tokens, seconds)) = figure("tokens").zip(figure("seconds")) {
                let (t, s) = sum.unwrap_or_default();
                *sum = Some((t + tokens, s + seconds));
            }
        }
    }

    fn points(line: &Line, start: u64) -> Vec<Value> {
        (0..)
            .zip(line)
            .map(|(i, sum): (u64, _)| {
                let rate = sum
                    .map(|(tokens, seconds)| tokens / seconds)
                    .filter(|rate| rate.is_finite());
                match rate {
                    Some(rate) => {
                        let t = start.saturating_add(i * STEP_S);
                        json!({"t": t, "rate": rate, "context": null})
                    }
                    None => Value::Null,
                }
            })
            .collect()
    }

    pub(super) fn answer(start: u64, series: &[Value], asked: &Asked) -> Value {
        let mut all: BTreeMap<&str, Configuration> = BTreeMap::new();
        for one in series {
            let row = one["backend"].as_str().and_then(row_of);
            let config = one["config"].as_str().filter(|id| is_generated_id(id));
            let (Some((engine, id)), Some(config), Some(name)) =
                (row, config, one["name"].as_str())
            else {
                continue;
            };
            if asked.config.as_deref().is_some_and(|c| c != config) {
                continue;
            }
            let entry = all.entry(config).or_insert_with(|| Configuration {
                name: String::new(),
                engine: engine.name(),
                instances: BTreeSet::new(),
                held: false,
                prefill: [None; PLACES],
                generation: [None; PLACES],
            });
            entry.name = name.to_string();
            entry.instances.insert(id.to_string());
            let mut of = [[None; PLACES]; 2];
            add(&mut of[0], &one["prefill"]);
            add(&mut of[1], &one["generation"]);
            entry.held |= of.iter().flatten().any(Option::is_some);
            if asked.instance.as_deref().is_none_or(|i| i == id) {
                add(&mut entry.prefill, &one["prefill"]);
                add(&mut entry.generation, &one["generation"]);
            }
        }
        let configurations: Vec<Value> = all
            .into_iter()
            .filter(|(_, c)| {
                let serves = |i: &str| c.instances.contains(i);
                c.held && asked.instance.as_deref().is_none_or(serves)
            })
            .map(|(config, c)| {
                json!({
                    "config": config, "name": c.name, "engine": c.engine,
                    "instances": c.instances, "untimed": 0, "average": null, "marks": [],
                    "prefill": points(&c.prefill, start),
                    "generation": points(&c.generation, start),
                })
            })
            .collect();
        json!({"range": "5m", "step": STEP_S, "start": start, "configurations": configurations})
    }
}
