//! GW4a: the refusals of the relay and their codes (ARCHITECTURE.md, "Errors" and
//! "Order of the checks"), and the limits with injected numbers.

mod common;

use std::time::Duration;

use common::relay::*;
use pai_gateway::Limits;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;

fn limits(f: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::DESIGN;
    f(&mut limits);
    limits
}

/// A rig over one `alpha` upstream that answers 200.
async fn alpha_rig(limits: Option<Limits>) -> (Upstream, Rig) {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], limits).await;
    (up, rig)
}

/// The `error.code` of a refusal body.
fn code_of(body: &str) -> String {
    let value: Value =
        serde_json::from_str(body).unwrap_or_else(|e| panic!("not JSON ({e}): {body}"));
    value["error"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test]
async fn gw4_a_body_without_a_model_is_400_invalid_body() {
    let (up, rig) = alpha_rig(None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        "{}",
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(code_of(&body), "invalid_body");
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_a_model_that_is_not_a_string_is_400_invalid_body() {
    let (_up, rig) = alpha_rig(None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        r#"{"model":5}"#,
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(code_of(&body), "invalid_body");
}

#[tokio::test]
async fn gw4_a_body_that_is_not_json_is_400_invalid_body() {
    let (_up, rig) = alpha_rig(None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        "{model",
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(code_of(&body), "invalid_body");
}

#[tokio::test]
async fn gw4_a_json_body_that_is_not_an_object_is_400_invalid_body() {
    let (_up, rig) = alpha_rig(None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        "[\"alpha\"]",
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(code_of(&body), "invalid_body");
}

/// Assumption: a body that names `model` twice is ambiguous, so it is refused as
/// `invalid_body` (the design says "no one string model"; it does not name this case).
#[tokio::test]
async fn gw4_a_body_with_the_model_key_twice_is_400_invalid_body() {
    let (up, rig) = alpha_rig(None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        r#"{"model":"alpha","model":"beta"}"#,
    )
    .await;
    assert_eq!(status, 400);
    assert_eq!(code_of(&body), "invalid_body");
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_an_unknown_model_is_404_model_not_found() {
    let (up, rig) = alpha_rig(None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        r#"{"model":"nope"}"#,
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(code_of(&body), "model_not_found");
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_a_listed_model_with_no_backend_up_is_503_model_unavailable() {
    // The source lists `alpha` on this backend, but nothing listens: its probe fails.
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    up.stop();
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 503);
    assert_eq!(code_of(&body), "model_unavailable");
}

#[tokio::test]
async fn gw4_a_body_over_the_limit_is_413_request_too_large() {
    let (up, rig) = alpha_rig(Some(limits(|l| l.body_bytes = 1024))).await;
    let pad = "x".repeat(2048);
    let body = format!(r#"{{"model":"alpha","pad":"{pad}"}}"#);
    let (status, _, text) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        &body,
    )
    .await;
    assert_eq!(status, 413);
    assert_eq!(code_of(&text), "request_too_large");
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_a_body_of_exactly_the_limit_is_relayed() {
    let (up, rig) = alpha_rig(Some(limits(|l| l.body_bytes = 1024))).await;
    let head = r#"{"model":"alpha","pad":""#;
    let tail = r#""}"#;
    let body = format!("{head}{}{tail}", "x".repeat(1024 - head.len() - tail.len()));
    assert_eq!(body.len(), 1024);
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        &body,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(up.hits(), 1);
}

#[tokio::test]
async fn gw4_a_body_that_takes_too_long_is_408_request_timeout() {
    let (up, rig) = alpha_rig(Some(limits(|l| l.body_time = Duration::from_millis(300)))).await;
    // The head says 100 bytes of body; only 10 are sent, and the socket stays open.
    let mut socket = TcpStream::connect(rig.addr).await.unwrap();
    let head = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: gateway\r\nAuthorization: {}\r\nContent-Length: 100\r\n\r\n{{\"model\":",
        rig.bearer()
    );
    socket.write_all(head.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let read = tokio::time::timeout(WAIT, async {
        let mut chunk = [0u8; 1024];
        while !answer.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = socket.read(&mut chunk).await.unwrap();
            if n == 0 {
                break;
            }
            answer.extend_from_slice(&chunk[..n]);
        }
    })
    .await;
    assert!(read.is_ok(), "no answer head within the bound");
    let text = String::from_utf8_lossy(&answer).into_owned();
    assert!(text.starts_with("HTTP/1.1 408"), "{text}");
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_a_request_past_the_in_flight_limit_is_429_with_retry_after_1() {
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        // GQ1a: with no queue this is the immediate 429 the test names (queue_length = 0).
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 0;
        })),
    )
    .await;
    let auth = rig.bearer();
    let first = tokio::spawn({
        let addr = rig.addr;
        let auth = auth.clone();
        async move {
            send(
                addr,
                "POST",
                "/v1/chat/completions",
                &[("authorization", &auth)],
                ALPHA.into(),
            )
            .await
        }
    });
    up.wait_hits(1).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 429);
    assert_eq!(live.headers.get("retry-after").unwrap(), "1");
    assert_eq!(
        code_of(&String::from_utf8_lossy(&live.all().await)),
        "too_many_requests"
    );
    release.notify_one();
    let first = first.await.unwrap().unwrap();
    assert_eq!(first.status, 200);
}

#[tokio::test]
async fn gw4_the_in_flight_check_comes_before_the_body_check() {
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            // GQ1a: no queue, so a full gateway answers 429 at once (queue_length = 0).
            l.queue_length = 0;
            l.body_bytes = 1024;
        })),
    )
    .await;
    let auth = rig.bearer();
    let first = tokio::spawn({
        let addr = rig.addr;
        let auth = auth.clone();
        async move {
            send(
                addr,
                "POST",
                "/v1/chat/completions",
                &[("authorization", &auth)],
                ALPHA.into(),
            )
            .await
        }
    });
    up.wait_hits(1).await;
    let big = format!(r#"{{"model":"alpha","pad":"{}"}}"#, "x".repeat(2048));
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        &big,
    )
    .await;
    assert_eq!(
        status, 429,
        "a full gateway answers 429 before it reads the size"
    );
    release.notify_one();
    let _ = first.await;
}

#[tokio::test]
async fn gw4_a_request_already_marked_as_relayed_is_508_gateway_loop() {
    let (up, rig) = alpha_rig(None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[
            ("authorization", &rig.bearer()),
            ("x-private-ai-gateway", "1"),
        ],
        ALPHA.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 508);
    assert_eq!(
        code_of(&String::from_utf8_lossy(&live.all().await)),
        "gateway_loop"
    );
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw4_without_a_key_an_unknown_model_is_401_not_404() {
    let (_up, rig) = alpha_rig(None).await;
    let (status, head, _) =
        post(rig.addr, "/v1/chat/completions", &[], r#"{"model":"nope"}"#).await;
    assert_eq!(status, 401);
    assert_eq!(head.get("www-authenticate").unwrap(), "Bearer");
}

#[tokio::test]
async fn gw4_an_error_body_has_the_design_shape_and_no_address() {
    let (_up, rig) = alpha_rig(None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        r#"{"model":"nope"}"#,
    )
    .await;
    assert_eq!(status, 404);
    let value: Value = serde_json::from_str(&body).unwrap();
    let error = &value["error"];
    assert_eq!(error["type"], "not_found_error");
    assert_eq!(error["code"], "model_not_found");
    assert!(error["param"].is_null(), "{body}");
    assert!(
        error["message"].as_str().is_some_and(|m| !m.is_empty()),
        "{body}"
    );
    assert!(!body.contains("127.0.0.1"), "an address leaked: {body}");
}
