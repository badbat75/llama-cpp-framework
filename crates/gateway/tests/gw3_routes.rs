//! GW3a: the allow list (ARCHITECTURE.md, "The relay", "Routes"): a route that is
//! not on it is 404, with a valid key too.

mod common;

use axum::http::StatusCode;
use common::*;

#[tokio::test]
async fn gw3_a_route_off_the_allow_list_is_404() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let router = gw.router();
    let auth = bearer(&key);
    for path in [
        "/slots",
        "/props",
        "/v1/stream",
        "/v1/chat/completions/control",
    ] {
        let (status, _) = call(&router, path, &[("authorization", &auth)]).await;
        assert_eq!(
            status,
            StatusCode::NOT_FOUND,
            "{path} is not on the allow list"
        );
    }
}

#[tokio::test]
async fn gw3_an_unknown_route_with_a_key_is_404_route_not_found() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let (status, _, body) =
        call_full(&gw.router(), "GET", "/slots", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let error: serde_json::Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(error["error"]["type"], "not_found_error", "{body}");
    assert_eq!(error["error"]["code"], "route_not_found", "{body}");
}

#[tokio::test]
async fn gw3_a_wrong_method_on_an_allowed_route_is_405_with_allow() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let (status, head, body) = call_full(
        &gw.router(),
        "POST",
        "/v1/models",
        &[("authorization", &auth)],
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{body}");
    let error: serde_json::Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(error["error"]["type"], "invalid_request_error", "{body}");
    assert_eq!(error["error"]["code"], "method_not_allowed", "{body}");
    assert!(head
        .get("allow")
        .is_some_and(|v| v.to_str().unwrap_or_default().contains("GET")));
}

#[tokio::test]
async fn gw3_options_with_a_key_is_405() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let (status, _, body) = call_full(
        &gw.router(),
        "OPTIONS",
        "/v1/models",
        &[("authorization", &auth)],
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{body}");
}

#[tokio::test]
async fn gw3_the_loop_guard_is_508_for_any_value() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let router = gw.router();
    let auth = bearer(&key);
    for values in [vec!["1"], vec!["true"], vec!["1", "1"]] {
        let mut headers = vec![("authorization", auth.as_str())];
        headers.extend(values.iter().map(|v| ("x-private-ai-gateway", *v)));
        let (status, _, body) = call_full(&router, "GET", "/v1/models", &headers).await;
        assert_eq!(status, StatusCode::LOOP_DETECTED, "{values:?}: {body}");
        let error: serde_json::Value = serde_json::from_str(&body).expect("a JSON body");
        assert_eq!(error["error"]["type"], "server_error", "{body}");
        assert_eq!(error["error"]["code"], "gateway_loop", "{body}");
    }
}

#[tokio::test]
async fn gw3_the_loop_guard_without_a_key_is_401() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let (status, _) = call(&gw.router(), "/v1/models", &[("x-private-ai-gateway", "1")]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
