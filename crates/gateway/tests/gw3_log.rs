//! GW3a: the request log line (ARCHITECTURE.md, "The request log"): one JSON
//! line per request when it ends, the key by its id, never its text, the
//! user agent cut at 256 characters.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};

/// The request lines of the log, parsed.
fn request_lines(log: &Memory) -> Vec<Value> {
    log.lines()
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|v| v["event"] == "request")
        .collect()
}

#[tokio::test]
async fn gw3_the_request_line_has_the_design_fields() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let (status, _) = call(
        &gw.router(),
        "/v1/models",
        &[("authorization", &auth), ("user-agent", "probe-test/1.0")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let lines = request_lines(&log);
    assert_eq!(lines.len(), 1, "one line per request: {:?}", log.lines());
    let line = &lines[0];
    assert_eq!(line["route"], "/v1/models");
    assert_eq!(line["status"], 200);
    assert_eq!(line["outcome"], "done");
    assert_eq!(line["key"], key.id.as_str());
    assert_eq!(line["user_agent"], "probe-test/1.0");
    assert!(line["ms"].is_number(), "{line}");
}

#[tokio::test]
async fn gw3_no_request_line_holds_the_key_text_or_its_secret() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let router = gw.router();
    let auth = bearer(&key);
    call(&router, "/v1/models", &[("authorization", &auth)]).await;
    let presented = format!("{}0", key.text);
    let wrong = format!("Bearer {presented}");
    call(&router, "/v1/models", &[("authorization", &wrong)]).await;
    let secret = &key.text[key.text.len() - 64..];
    for line in log.lines() {
        assert!(!line.contains(&key.text), "the key text is logged: {line}");
        assert!(
            !line.contains(&presented),
            "the rejected key text is logged: {line}"
        );
        assert!(!line.contains(secret), "the secret is logged: {line}");
    }
}

#[tokio::test]
async fn gw3_a_401_line_names_no_key() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    call(&gw.router(), "/v1/models", &[]).await;
    let lines = request_lines(&log);
    assert_eq!(lines.len(), 1, "{:?}", log.lines());
    assert_eq!(lines[0]["status"], 401);
    assert!(lines[0].get("key").is_none(), "{}", lines[0]);
}

#[tokio::test]
async fn gw3_the_user_agent_is_cut_at_256_characters() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let long = "u".repeat(300);
    call(
        &gw.router(),
        "/v1/models",
        &[("authorization", &auth), ("user-agent", &long)],
    )
    .await;
    let lines = request_lines(&log);
    assert_eq!(lines.len(), 1, "{:?}", log.lines());
    assert_eq!(lines[0]["user_agent"].as_str().map(str::len), Some(256));
}

/// The lines of one event, parsed.
fn events(log: &Memory, event: &str) -> Vec<Value> {
    log.lines()
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|v| v["event"] == event)
        .collect()
}

#[tokio::test]
async fn gw3_a_backend_never_up_that_fails_logs_one_down_line() {
    let key = drawn("0000000a", 0xa1);
    let (addr, _) =
        backend_on_loopback(Reply::Status(axum::http::StatusCode::INTERNAL_SERVER_ERROR)).await;
    let (gw, log) = new_gateway();
    let answer = config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    );
    gw.pull(&FakeSource::answering(answer));
    gw.probe_round().await;
    gw.probe_round().await;
    gw.probe_round().await;
    let downs = events(&log, "backend")
        .into_iter()
        .filter(|v| v["state"] == "down")
        .count();
    assert_eq!(downs, 1, "{:?}", log.lines());
}

#[tokio::test]
async fn gw3_a_row_that_only_stopped_or_moved_logs_no_down_line() {
    let key = drawn("0000000a", 0xa1);
    let (addr, _) = backend_on_loopback(listing(&["alpha"])).await;
    let (gw, log) = new_gateway();
    let source = FakeSource::answering(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "running",
            &[("alpha", "p1")],
        )],
    ));
    gw.pull(&source);
    gw.probe_round().await;
    source.set(Ok(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            addr,
            "stopped",
            &[("alpha", "p1")],
        )],
    )));
    gw.pull(&source);
    let (moved, _) = backend_on_loopback(listing(&["alpha"])).await;
    source.set(Ok(config(
        &[&key],
        vec![backend(
            "llama.cpp-00000001",
            moved,
            "running",
            &[("alpha", "p1")],
        )],
    )));
    gw.pull(&source);
    let downs = events(&log, "backend")
        .into_iter()
        .filter(|v| v["state"] == "down")
        .count();
    assert_eq!(downs, 0, "{:?}", log.lines());
}

#[tokio::test]
async fn gw3_a_failing_source_logs_one_line_on_its_edge() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    let source = FakeSource::answering(config(&[&key], vec![]));
    source.set(FakeSource::gone());
    gw.pull(&source);
    gw.pull(&source);
    gw.pull(&source);
    assert_eq!(events(&log, "source").len(), 1, "{:?}", log.lines());
}

#[tokio::test]
async fn gw3_a_call_that_gets_no_reply_is_logged_as_no_reply() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    let source = FakeSource::answering(config(&[&key], vec![]));
    source.set(FakeSource::gone());
    gw.pull(&source);
    let lines = events(&log, "source");
    assert_eq!(
        lines.first().map(|v| v["outcome"].clone()),
        Some(json!("no reply")),
        "{:?}",
        log.lines()
    );
}

#[tokio::test]
async fn gw3_a_bad_answer_is_logged_as_bad_answer() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    let mut bad = config(&[&key], vec![]);
    bad.keys[0].sha256 = "short".into();
    gw.pull(&FakeSource::answering(bad));
    let lines = events(&log, "source");
    assert_eq!(
        lines.first().map(|v| v["outcome"].clone()),
        Some(json!("bad answer")),
        "{:?}",
        log.lines()
    );
}

#[tokio::test]
async fn gw3_a_key_text_in_the_path_is_not_logged() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let path = format!("/slots/{}", key.text);
    call(&gw.router(), &path, &[("authorization", &auth)]).await;
    let secret = &key.text[key.text.len() - 64..];
    for line in log.lines() {
        assert!(
            !line.contains(&key.text) && !line.contains(secret),
            "{line}"
        );
    }
}

#[tokio::test]
async fn gw3_a_key_text_in_the_user_agent_is_not_logged_on_a_401() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let agent = format!("probe {}", key.text);
    call(&gw.router(), "/v1/models", &[("user-agent", &agent)]).await;
    for line in log.lines() {
        assert!(!line.contains(&key.text), "{line}");
    }
}

#[tokio::test]
async fn gw3_the_query_string_is_not_logged() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    call(&gw.router(), "/v1/models?x=1", &[("authorization", &auth)]).await;
    let lines = request_lines(&log);
    assert_eq!(lines.len(), 1, "{:?}", log.lines());
    assert_eq!(lines[0]["route"], "/v1/models");
    assert!(!log.lines().iter().any(|line| line.contains("x=1")));
}

#[tokio::test]
async fn gw3_quote_and_backslash_in_the_user_agent_give_one_parsable_line() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let agent = r#"a"b\c"#;
    call(
        &gw.router(),
        "/v1/models",
        &[("authorization", &auth), ("user-agent", agent)],
    )
    .await;
    let lines = request_lines(&log);
    assert_eq!(lines.len(), 1, "{:?}", log.lines());
    assert_eq!(lines[0]["user_agent"], agent);
}

#[tokio::test]
async fn gw3_a_bare_64_hex_secret_in_the_path_is_not_logged() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let secret = &key.text[key.text.len() - 64..];
    call(
        &gw.router(),
        &format!("/slots/{secret}"),
        &[("authorization", &auth)],
    )
    .await;
    for line in log.lines() {
        assert!(!line.contains(secret), "the bare secret is logged: {line}");
    }
}

#[tokio::test]
async fn gw3_a_bare_64_hex_secret_in_the_user_agent_is_not_logged() {
    let key = drawn("0000000a", 0xa1);
    let (gw, log) = new_gateway();
    gw.pull(&FakeSource::answering(config(&[&key], vec![])));
    let auth = bearer(&key);
    let secret = &key.text[key.text.len() - 64..];
    let agent = format!("probe {secret}");
    call(
        &gw.router(),
        "/v1/models",
        &[("authorization", &auth), ("user-agent", &agent)],
    )
    .await;
    for line in log.lines() {
        assert!(!line.contains(secret), "the bare secret is logged: {line}");
    }
}
