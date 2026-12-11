//! NK5 (ARCHITECTURE.md "No key, no header"): the gateway honours `keyless`.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::Value;

fn keyless_config() -> pai_core::client::GatewayConfig {
    let mut c = config(&[], vec![]);
    c.keyless = true;
    c
}

fn keyless_gateway() -> (pai_gateway::Gateway, std::sync::Arc<Memory>, FakeSource) {
    let (gw, log) = new_gateway();
    let source = FakeSource::answering(keyless_config());
    gw.pull(&source);
    (gw, log, source)
}

#[tokio::test]
async fn nk5_keyless_serves_a_request_with_no_header() {
    let (gw, _log, _s) = keyless_gateway();
    let (status, _) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn nk5_keyless_ignores_a_stale_bearer_key() {
    let (gw, _log, _s) = keyless_gateway();
    let stale = drawn("0000000a", 0xa1);
    let auth = bearer(&stale);
    let (status, _) = call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::OK, "a deleted key still sent");
}

#[tokio::test]
async fn nk5_keyless_does_not_read_a_malformed_or_repeated_header() {
    let (gw, _log, _s) = keyless_gateway();
    let router = gw.router();
    let (status, _) = call(&router, "/v1/models", &[("authorization", "Basic YTpi")]).await;
    assert_eq!(status, StatusCode::OK, "a Basic credential");
    let (status, _) = call(
        &router,
        "/v1/models",
        &[("authorization", "Bearer a"), ("authorization", "Bearer b")],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "a repeated header");
    let (status, _) = call(&router, "/v1/models", &[("x-api-key", "junk")]).await;
    assert_eq!(status, StatusCode::OK, "an X-Api-Key");
}

#[tokio::test]
async fn nk5_a_keyless_request_line_has_no_key_field() {
    let (gw, log, _s) = keyless_gateway();
    let (status, _) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::OK);
    let lines: Vec<Value> = log
        .lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["event"] == "request")
        .collect();
    assert_eq!(lines.len(), 1, "{:?}", log.lines());
    assert!(lines[0].get("key").is_none(), "{}", lines[0]);
}

#[tokio::test]
async fn nk5_with_keys_a_missing_or_wrong_key_is_401() {
    let key = drawn("0000000a", 0xa1);
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let router = gw.router();
    let (status, _) = call(&router, "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "no header");
    let other = bearer(&drawn("0000000a", 0xb2));
    let (status, _) = call(&router, "/v1/models", &[("authorization", &other)]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "a wrong key");
}

#[tokio::test]
async fn nk5_an_answer_with_no_keys_and_not_keyless_is_401() {
    let (gw, _log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[], vec![])));
    let (status, _) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn nk5_no_answer_yet_is_503_whether_or_not_the_source_is_keyless() {
    let (gw, _log) = new_gateway();
    gw.pull(&{
        let s = FakeSource::answering(keyless_config());
        s.set(FakeSource::gone());
        s
    });
    let (status, _) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "pull failed");
    let (gw, _log) = new_gateway();
    let (status, _) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "never pulled");
}

#[tokio::test]
async fn nk5_a_keyless_answer_with_a_key_is_refused_and_the_last_good_stays() {
    let (gw, _log, source) = keyless_gateway();
    let key = drawn("0000000a", 0xa1);
    let mut bad = config(&[&key], vec![]);
    bad.keyless = true;
    source.set(Ok(bad));
    gw.pull(&source);
    let (status, _) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::OK, "the keyless answer stays");
}

#[tokio::test]
async fn nk5_a_contradiction_as_the_first_answer_is_no_answer() {
    let (gw, _log) = new_gateway();
    let key = drawn("0000000a", 0xa1);
    let mut bad = config(&[&key], vec![]);
    bad.keyless = true;
    gw.pull(&FakeSource::answering(bad));
    let auth = bearer(&key);
    let (status, _) = call(&gw.router(), "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn nk5_a_failed_pull_keeps_the_last_goods_keyless() {
    let (gw, _log, source) = keyless_gateway();
    source.set(FakeSource::gone());
    gw.pull(&source);
    let (status, _) = call(&gw.router(), "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn nk5_a_new_key_closes_a_keyless_gateway_at_the_next_pull() {
    let (gw, _log, source) = keyless_gateway();
    let key = drawn("0000000a", 0xa1);
    source.set(Ok(config(&[&key], vec![])));
    gw.pull(&source);
    let router = gw.router();
    let (status, _) = call(&router, "/v1/models", &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let auth = bearer(&key);
    let (status, _) = call(&router, "/v1/models", &[("authorization", &auth)]).await;
    assert_eq!(status, StatusCode::OK);
}

/// The `mode` of every `auth` line the log holds, in order.
fn auth_modes(log: &Memory) -> Vec<String> {
    log.lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["event"] == "auth")
        .map(|v| v["mode"].as_str().unwrap_or("?").to_string())
        .collect()
}

#[tokio::test]
async fn nk5_the_first_keyless_pull_logs_one_open_auth_line() {
    let (_gw, log, _s) = keyless_gateway();
    assert_eq!(auth_modes(&log), ["open"], "{:?}", log.lines());
}

#[tokio::test]
async fn nk5_a_second_identical_pull_logs_no_auth_line() {
    let (gw, log, source) = keyless_gateway();
    gw.pull(&source);
    assert_eq!(auth_modes(&log), ["open"]);
}

#[tokio::test]
async fn nk5_a_switch_to_keys_logs_one_keys_line_and_back_one_open() {
    let (gw, log, source) = keyless_gateway();
    let key = drawn("0000000a", 0xa1);
    source.set(Ok(config(&[&key], vec![])));
    gw.pull(&source);
    assert_eq!(auth_modes(&log), ["open", "keys"]);
    source.set(Ok(keyless_config()));
    gw.pull(&source);
    assert_eq!(auth_modes(&log), ["open", "keys", "open"]);
}

#[tokio::test]
async fn nk5_a_first_answer_with_keys_logs_keys() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    assert_eq!(auth_modes(&log), ["keys"]);
}

#[tokio::test]
async fn nk5_a_failed_or_refused_pull_logs_no_auth_line() {
    let (gw, log, source) = keyless_gateway();
    source.set(FakeSource::gone());
    gw.pull(&source);
    let key = drawn("0000000a", 0xa1);
    let mut bad = config(&[&key], vec![]);
    bad.keyless = true;
    source.set(Ok(bad));
    gw.pull(&source);
    assert_eq!(auth_modes(&log), ["open"], "no line from either pull");
    source.set(Ok(keyless_config()));
    gw.pull(&source);
    assert_eq!(auth_modes(&log), ["open"], "same mode again: still none");
}

#[tokio::test]
async fn nk5_a_keyless_relay_with_a_wrong_bearer_reaches_the_backend() {
    use common::relay::*;
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let mut cfg = keyless_config();
    cfg.backends = vec![backend(
        "llama.cpp-00000001",
        up.addr,
        "running",
        &[("alpha", "p1")],
    )];
    let (gw, _log) = new_gateway();
    let gw = std::sync::Arc::new(gw);
    gw.pull(&FakeSource::answering(cfg));
    gw.probe_round().await;
    let addr = serve_router(gw).await;
    let stale = bearer(&drawn("0000000a", 0xa1));
    let (status, _, _) = post(
        addr,
        "/v1/chat/completions",
        &[
            ("authorization", &stale),
            ("content-type", "application/json"),
        ],
        r#"{"model":"alpha","messages":[]}"#,
    )
    .await;
    assert_eq!(status, 200);
    let seen = up.seen();
    assert_eq!(seen.len(), 1, "the backend got the request: {seen:?}");
    assert!(
        !seen[0].has("authorization"),
        "the stale key is not sent on"
    );
}
