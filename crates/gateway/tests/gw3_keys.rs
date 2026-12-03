//! GW3a: the key check of `/v1/models` (ARCHITECTURE.md, "The gateway (R11",
//! "Keys" and "Who writes what"): a Bearer key, constant-time, one 401 shape,
//! never echoed; no answer yet is 503 for everyone.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::Value;

/// A gateway that has pulled one answer holding `key`.
fn pulled(key: &Drawn) -> pai_gateway::Gateway {
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[key], vec![])));
    gw
}

/// The same key text with its last digit changed.
fn one_digit_off(text: &str) -> String {
    let mut changed = text.to_string();
    let last = changed.pop().expect("a key text");
    changed.push(if last == '0' { '1' } else { '0' });
    changed
}

#[tokio::test]
async fn gw3_no_answer_yet_is_503_for_every_request() {
    let (gw, _log) = new_gateway();
    let router = gw.router();
    let key = drawn("0000000a", 0xa1);
    let (status, _) = call(&router, "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "no key sent");
    let auth = bearer(&key);
    let (status, _) = call(&router, "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "a key sent");
}

#[tokio::test]
async fn gw3_a_request_with_no_bearer_key_is_401() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, _) = call(&router, "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "no Authorization header");
    let (status, _) = call(&router, "/v1/models", &[("authorization", "Basic YTpi")]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "a Basic credential");
}

#[tokio::test]
async fn gw3_a_valid_key_is_200() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let auth = bearer(&key);
    let (status, _) = call(&router, "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn gw3_a_key_with_one_digit_changed_is_401() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let wrong = format!("Bearer {}", one_digit_off(&key.text));
    let (status, _) = call(&router, "/v1/models", &[("authorization", &wrong)]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn gw3_a_401_has_the_error_shape_of_the_design() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, body) = call(&router, "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let json: Value = serde_json::from_str(&body).expect("a JSON body");
    let error = &json["error"];
    assert!(
        error["message"].as_str().is_some_and(|m| !m.is_empty()),
        "{body}"
    );
    assert!(error["type"].is_string(), "{body}");
    assert!(error["code"].is_string(), "{body}");
    assert!(error["param"].is_null(), "{body}");
}

#[tokio::test]
async fn gw3_a_401_never_echoes_the_presented_key() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let presented = one_digit_off(&key.text);
    let auth = format!("Bearer {presented}");
    let (status, body) = call(&router, "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!body.contains(&presented), "the 401 echoes the key: {body}");
}

#[tokio::test]
async fn gw3_a_deleted_key_is_401_after_the_next_pull() {
    let kept = drawn("0000000a", 0xa1);
    let removed = drawn("0000000b", 0xb2);
    let (gw, _log) = new_gateway();
    let source = FakeSource::answering(config(&[&kept, &removed], vec![]));
    gw.pull(&source);
    let router = gw.router();
    let removed_auth = bearer(&removed);
    let (status, _) = call(&router, "/v1/models", &[("authorization", &removed_auth)]).await;
    assert_eq!(status, StatusCode::OK, "before the delete");

    source.set(Ok(config(&[&kept], vec![])));
    gw.pull(&source);
    let (status, _) = call(&router, "/v1/models", &[("authorization", &removed_auth)]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "after the next pull");
    let kept_auth = bearer(&kept);
    let (status, _) = call(&router, "/v1/models", &[("authorization", &kept_auth)]).await;
    assert_eq!(status, StatusCode::OK, "the kept key still works");
}

#[tokio::test]
async fn gw3_a_401_has_type_authentication_error_and_code_invalid_api_key() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, _, body) = call_full(&router, "GET", "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let error: Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(error["error"]["type"], "authentication_error", "{body}");
    assert_eq!(error["error"]["code"], "invalid_api_key", "{body}");
}

#[tokio::test]
async fn gw3_a_401_carries_www_authenticate_bearer() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, head, body) = call_full(&router, "GET", "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    assert_eq!(
        head.get("www-authenticate").map(|v| v.to_str().unwrap()),
        Some("Bearer")
    );
}

#[tokio::test]
async fn gw3_no_answer_yet_is_503_with_type_unavailable_error_and_code_not_ready() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    let auth = bearer(&key);
    let (status, _, body) = call_full(
        &gw.router(),
        "GET",
        "/v1/models",
        &[("authorization", &auth)],
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    let error: Value = serde_json::from_str(&body).expect("a JSON body");
    assert_eq!(error["error"]["type"], "unavailable_error", "{body}");
    assert_eq!(error["error"]["code"], "not_ready", "{body}");
}

#[tokio::test]
async fn gw3_an_unknown_route_without_a_key_is_401() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, _) = call(&router, "/slots", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn gw3_the_bearer_scheme_is_read_in_any_letter_case() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    for scheme in ["bearer", "BEARER"] {
        let auth = format!("{scheme} {}", key.text);
        let (status, _) = call(&router, "/v1/models", &[("authorization", &auth)]).await;
        assert_eq!(status, StatusCode::OK, "scheme {scheme}");
    }
}

#[tokio::test]
async fn gw3_x_api_key_is_read_when_there_is_no_authorization() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, _) = call(&router, "/v1/models", &[("x-api-key", &key.text)]).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn gw3_a_non_empty_authorization_decides_alone() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let wrong = format!("Bearer {}", one_digit_off(&key.text));
    let (status, _) = call(
        &router,
        "/v1/models",
        &[("authorization", &wrong), ("x-api-key", &key.text)],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn gw3_an_empty_authorization_falls_through_to_x_api_key() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, _) = call(
        &router,
        "/v1/models",
        &[("authorization", ""), ("x-api-key", &key.text)],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn gw3_a_repeated_authorization_is_401_even_when_both_are_valid() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let auth = bearer(&key);
    let (status, _) = call(
        &router,
        "/v1/models",
        &[("authorization", &auth), ("authorization", &auth)],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn gw3_health_is_answered_without_a_key_before_any_answer() {
    let (gw, _log) = new_gateway();
    let (status, _) = call(&gw.router(), "/health", &[]).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn gw3_a_repeated_x_api_key_is_401() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, _) = call(
        &router,
        "/v1/models",
        &[("x-api-key", &key.text), ("x-api-key", &key.text)],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn gw3_a_non_text_authorization_is_401() {
    use axum::body::Body;
    use axum::http::{HeaderValue, Request};
    use tower::ServiceExt;
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let request = Request::builder()
        .uri("/v1/models")
        .header(
            "authorization",
            HeaderValue::from_bytes(b"Bearer \xff").unwrap(),
        )
        .body(Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn gw3_options_without_a_key_is_401() {
    let key = drawn("0000000a", 0xa1);
    let router = pulled(&key).router();
    let (status, _, _) = call_full(&router, "OPTIONS", "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
