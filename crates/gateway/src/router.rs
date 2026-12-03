//! The HTTP routes (ARCHITECTURE.md, "Errors" and "Order of the checks"): one
//! handler for every request, the checks in the design's order, and
//! `GET /v1/models`. Each request is written to the log when its handler ends,
//! from a guard's drop, so a request that never answers is written too.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{ALLOW, USER_AGENT, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::{auth, log, Shared};

/// The routes the gateway serves: the rest are 404.
const ALLOWED_ROUTES: &[&str] = &["/v1/models"];

/// The header a relayed request carries: a gateway reached by one is refused.
const LOOP_HEADER: &str = "x-private-ai-gateway";

pub fn router(shared: Arc<Shared>) -> Router {
    Router::new().fallback(handle).with_state(shared)
}

/// One request's line, written when the guard drops.
struct RequestLine {
    shared: Arc<Shared>,
    started: Instant,
    route: String,
    user_agent: Option<String>,
    client: Option<String>,
    key: Option<String>,
    status: Option<u16>,
}

impl Drop for RequestLine {
    fn drop(&mut self) {
        let (outcome, status) = match self.status {
            Some(status) if (200..300).contains(&status) => ("done", Some(status)),
            Some(status) => ("refused", Some(status)),
            None => ("client-closed", None),
        };
        let line = log::request(
            &self.route,
            status,
            outcome,
            self.started.elapsed().as_millis(),
            self.user_agent.as_deref(),
            self.key.as_deref(),
            self.client.as_deref(),
        );
        self.shared.log.line(&line);
    }
}

async fn handle(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    // The peer, when the server recorded it (`into_make_service_with_connect_info`);
    // a request built in process has none, and its line omits it.
    let client = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(peer)| peer.to_string());
    let (parts, _body) = request.into_parts();
    let mut line = RequestLine {
        shared: shared.clone(),
        started: Instant::now(),
        route: parts.uri.path().to_string(),
        user_agent: parts
            .headers
            .get(USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string),
        client,
        key: None,
        status: None,
    };
    let (response, key) = answer(&shared, &parts.method, &parts.uri, &parts.headers);
    line.status = Some(response.status().as_u16());
    line.key = key;
    response
}

/// The answer to a request and the id of its key, once it is authenticated.
fn answer(
    shared: &Shared,
    method: &Method,
    uri: &Uri,
    headers: &HeaderMap,
) -> (Response, Option<String>) {
    if method == Method::GET && uri.path() == "/health" {
        return (Json(json!({"status": "ok"})).into_response(), None);
    }
    let Some(answer) = shared.current() else {
        let message = pai_core::strings::t("gateway-not-ready");
        return (
            refusal(
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable_error",
                "not_ready",
                message,
            ),
            None,
        );
    };
    let Some(key) = auth::authenticate(&answer, headers) else {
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
        return (response, None);
    };
    if headers.contains_key(LOOP_HEADER) {
        let message = pai_core::strings::t("gateway-loop");
        return (
            refusal(
                StatusCode::LOOP_DETECTED,
                "server_error",
                "gateway_loop",
                message,
            ),
            Some(key),
        );
    }
    if !ALLOWED_ROUTES.contains(&uri.path()) {
        let message = pai_core::strings::t("gateway-route-not-found");
        return (
            refusal(
                StatusCode::NOT_FOUND,
                "not_found_error",
                "route_not_found",
                message,
            ),
            Some(key),
        );
    }
    if method != Method::GET {
        let message = pai_core::strings::t("gateway-method-not-allowed");
        let mut response = refusal(
            StatusCode::METHOD_NOT_ALLOWED,
            "invalid_request_error",
            "method_not_allowed",
            message,
        );
        response
            .headers_mut()
            .insert(ALLOW, HeaderValue::from_static("GET"));
        return (response, Some(key));
    }
    (models(shared), Some(key))
}

/// `GET /v1/models`: each listed name once, sorted, in the design's fields.
fn models(shared: &Shared) -> Response {
    let names: BTreeSet<String> = shared.listed();
    let data: Vec<Value> = names
        .iter()
        .map(|name| json!({"id": name, "object": "model", "created": 0, "owned_by": "private-ai"}))
        .collect();
    Json(json!({"object": "list", "data": data})).into_response()
}

/// A refusal in the design's error shape; `message` is a text of `cli.toml`.
fn refusal(status: StatusCode, kind: &str, code: &str, message: String) -> Response {
    let body = json!({"error": {
        "message": message,
        "type": kind,
        "param": null,
        "code": code,
    }});
    (status, Json(body)).into_response()
}
