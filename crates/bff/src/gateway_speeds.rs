//! `GET /api/gateway/speeds?range=<r>[&config=<id>][&instance=<id>][&poll=1]`
//! (`ARCHITECTURE.md`, "The history of the engines' speeds, and the live
//! charts", (7)). The query is judged before anybody is asked. At `5m` the
//! gateway's admin socket is asked `{"read": "speeds"}`, the instances of each
//! configuration are added up and the answer is rebuilt field by field: 503
//! `gateway-unreachable`, 422 `gateway-traffic-unsupported` (an older gateway),
//! 502 `client-other`; on Windows 422 `gateway-not-installed`. The other ranges
//! have no holder yet: 503 `metrics-unavailable`.

use crate::session::{error, Sessions};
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

/// The route, the gateway's socket at `gateway`, its answer bounded by `timeout`.
pub(crate) fn route(
    sessions: Arc<Sessions>,
    gateway: PathBuf,
    timeout: Duration,
) -> axum::routing::MethodRouter {
    axum::routing::get(move |RawQuery(query): RawQuery, headers: HeaderMap| {
        read(sessions.clone(), gateway.clone(), timeout, query, headers)
    })
}

async fn read(
    sessions: Arc<Sessions>,
    gateway: PathBuf,
    timeout: Duration,
    query: Option<String>,
    headers: HeaderMap,
) -> Response {
    if crate::metrics::history_session(&sessions, &headers, query.as_deref()).is_none() {
        return error(StatusCode::UNAUTHORIZED, "session-required", &[]);
    }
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
    if range != "5m" {
        return match config {
            None => error(StatusCode::BAD_REQUEST, "metrics-bad-series", &[]),
            Some(_) => error(StatusCode::SERVICE_UNAVAILABLE, "metrics-unavailable", &[]),
        };
    }
    live(gateway, timeout, Asked { config, instance }).await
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
