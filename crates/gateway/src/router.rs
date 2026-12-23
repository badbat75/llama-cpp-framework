//! The HTTP routes (ARCHITECTURE.md, "Errors" and "Order of the checks"): one
//! handler for every request, the checks in the design's order, `GET /v1/models`
//! and the hand-over to the relay. Each request is written to the log when it
//! ends, from the line guard's drop (line.rs), so a request that never answers is
//! written too.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{ALLOW, RETRY_AFTER, WWW_AUTHENTICATE};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::line::RequestLine;
use crate::traffic::Phase;
use crate::{auth, metrics, relay, Shared, Waiter};

/// The route `GET /v1/models` answers itself; the relay routes are below. The
/// rest are 404.
pub(crate) const MODELS_ROUTE: &str = "/v1/models";

/// The path the gateway offers: the prefix of the routes below.
#[cfg(unix)]
pub(crate) const API_PATH: &str = "/v1";

/// The metrics route (ARCHITECTURE.md, "Metrics"): `GET` only, behind the key
/// rule of every route, like the models.
pub(crate) const METRICS_ROUTE: &str = "/metrics";

/// The routes a backend answers, `POST` with a JSON body.
pub(crate) const RELAY_ROUTES: &[&str] = &[
    "/v1/chat/completions",
    "/v1/completions",
    "/v1/responses",
    "/v1/embeddings",
    "/v1/rerank",
];

/// The header a relayed request carries: a gateway reached by one is refused.
pub(crate) const LOOP_HEADER: &str = "x-private-ai-gateway";

pub fn router(shared: Arc<Shared>) -> Router {
    Router::new().fallback(handle).with_state(shared)
}

async fn handle(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let mut line = RequestLine::new(&shared, &parts);
    if head_len(&parts) > shared.limits.max_head {
        let message = pai_core::strings::t("gateway-header-too-large");
        return line.send(refusal(
            StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
            "invalid_request_error",
            "header_too_large",
            message,
        ));
    }
    if parts.method == Method::GET && parts.uri.path() == "/health" {
        return line.send(Json(json!({"status": "ok"})).into_response());
    }
    let Some(answer) = shared.current() else {
        let message = pai_core::strings::t("gateway-not-ready");
        return line.send(refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable_error",
            "not_ready",
            message,
        ));
    };
    // No key, no header (ARCHITECTURE.md, "No key, no header"): a keyless answer
    // reads no credential at all, and the line's key stays None.
    if !answer.keyless {
        let Some(key) = auth::authenticate(&answer, &parts.headers) else {
            let message = pai_core::strings::t("gateway-key-invalid");
            let mut response = refusal(
                StatusCode::UNAUTHORIZED,
                "authentication_error",
                "invalid_api_key",
                message,
            );
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
            return line.send(response);
        };
        line.key = Some(key);
    }
    if parts.headers.contains_key(LOOP_HEADER) {
        let message = pai_core::strings::t("gateway-loop");
        return line.send(refusal(
            StatusCode::LOOP_DETECTED,
            "server_error",
            "gateway_loop",
            message,
        ));
    }
    let path = parts.uri.path();
    let (allowed, method) = if path == MODELS_ROUTE || path == METRICS_ROUTE {
        ("GET", Method::GET)
    } else if RELAY_ROUTES.contains(&path) {
        ("POST", Method::POST)
    } else {
        let message = pai_core::strings::t("gateway-route-not-found");
        return line.send(refusal(
            StatusCode::NOT_FOUND,
            "not_found_error",
            "route_not_found",
            message,
        ));
    };
    if parts.method != method {
        let message = pai_core::strings::t("gateway-method-not-allowed");
        let mut response = refusal(
            StatusCode::METHOD_NOT_ALLOWED,
            "invalid_request_error",
            "method_not_allowed",
            message,
        );
        response
            .headers_mut()
            .insert(ALLOW, HeaderValue::from_static(allowed));
        return line.send(response);
    }
    if method == Method::GET {
        if path == METRICS_ROUTE {
            return line.send(metrics::answer(&shared));
        }
        let response = models(&shared);
        shared.traffic.listed();
        return line.send(response);
    }
    let permit = match shared.places.clone().try_acquire_owned() {
        Ok(permit) => permit,
        // Over the cap: a ticket from the queue, then a bounded wait for a place
        // (GQ1, ARCHITECTURE.md "Waiting for a place"); tokio serves the waiters
        // in order, and a client that leaves drops the future, freeing its ticket.
        // The queue full is the 429 of today, before any body is read.
        Err(_) => {
            let Ok(_ticket) = shared.queue.clone().try_acquire_owned() else {
                let message = pai_core::strings::t("gateway-too-many-requests");
                let mut response = refusal(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limit_error",
                    "too_many_requests",
                    message,
                );
                response
                    .headers_mut()
                    .insert(RETRY_AFTER, HeaderValue::from_static("1"));
                return line.send(response);
            };
            line.flow.to(Phase::Queued, None, None);
            let waiter = Waiter::new(shared.clone(), &mut line);
            let place = tokio::time::timeout(
                shared.limits.queue_wait,
                shared.places.clone().acquire_owned(),
            )
            .await;
            // The wait ends here, however it ends: the count drops and the line
            // carries the time waited.
            drop(waiter);
            match place {
                Ok(Ok(permit)) => permit,
                _ => {
                    line.outcome = Some("wait-timeout");
                    let message = pai_core::strings::t("gateway-queue-timeout");
                    let mut response = refusal(
                        StatusCode::TOO_MANY_REQUESTS,
                        "rate_limit_error",
                        "queue_timeout",
                        message,
                    );
                    response
                        .headers_mut()
                        .insert(RETRY_AFTER, HeaderValue::from_static("1"));
                    return line.send(response);
                }
            }
        }
    };
    line.flow.to(Phase::Receiving, None, None);
    relay::forward(&shared, line, permit, &parts, body).await
}

/// The size of a request's head as parsed: the method, the target and each header
/// with its separators. hyper's own buffer bound is not an exact cap (a head read
/// in one burst passes it), so this is the cap the design names; a head beyond
/// hyper's buffer still gets hyper's own bare 431.
fn head_len(parts: &Parts) -> usize {
    let line = parts.method.as_str().len()
        + parts
            .uri
            .path_and_query()
            .map_or(0, |target| target.as_str().len());
    parts.headers.iter().fold(line, |sum, (name, value)| {
        sum + name.as_str().len() + value.len() + 4
    })
}

/// `GET /v1/models`: each listed name once, sorted, in the design's fields.
fn models(shared: &Shared) -> Response {
    let mut names: BTreeSet<String> = shared.listed();
    // A name does not vanish while its instance is on its way up or down (GW7a2).
    shared.add_held_names(&mut names);
    let data: Vec<Value> = shared
        .tagged(names)
        .iter()
        .map(|(name, tags)| {
            json!({"id": name, "object": "model", "created": 0, "owned_by": "private-ai",
                "tags": tags})
        })
        .collect();
    Json(json!({"object": "list", "data": data})).into_response()
}

/// A refusal in the design's error shape; `message` is a text of `cli.toml`.
pub(crate) fn refusal(status: StatusCode, kind: &str, code: &str, message: String) -> Response {
    (status, Json(error_body(kind, code, message))).into_response()
}

/// The design's error shape.
pub(crate) fn error_body(kind: &str, code: &str, message: String) -> Value {
    json!({"error": {
        "message": message,
        "type": kind,
        "param": null,
        "code": code,
    }})
}
