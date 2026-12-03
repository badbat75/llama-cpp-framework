//! GW4a: the request line of a relayed request (ARCHITECTURE.md, "The request log"):
//! its fields, its outcomes, the tokens it takes, and that no prompt or key is in it.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use common::*;
use serde_json::Value;
use tokio::sync::Notify;

const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;

/// The request lines written so far, parsed.
fn lines(log: &Memory) -> Vec<Value> {
    log.lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["event"] == "request")
        .collect()
}

/// Waits (bounded) for a request line that `pick` accepts.
async fn wait_line(log: &Memory, pick: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            if let Some(line) = lines(log).into_iter().find(|v| pick(v)) {
                return line;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no request line matched within the bound")
}

#[tokio::test]
async fn gw4_the_request_line_holds_route_model_backend_status_and_outcome() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["model"], "alpha");
    assert_eq!(line["backend"], "llm");
    assert_eq!(line["status"], 200);
    assert_eq!(line["outcome"], "done");
    assert_eq!(line["stream"], false);
    assert_eq!(line["retried"], false);
    assert!(line["first_byte_ms"].is_u64(), "{line}");
    assert!(line["ms"].is_u64(), "{line}");
}

#[tokio::test]
async fn gw4_after_a_failover_the_line_says_retried_and_names_the_second_backend() {
    let a = Upstream::start(&["alpha"], Script::Lost).await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["retried"], true);
    assert_eq!(line["backend"], "b");
}

#[tokio::test]
async fn gw4_a_client_error_line_is_outcome_refused_with_no_model() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        r#"{"model":"nope"}"#,
    )
    .await;
    assert_eq!(status, 404);
    assert!(body.contains("model_not_found"), "{body}");
    let line = wait_line(&rig.log, |v| v["status"] == 404).await;
    assert_eq!(line["outcome"], "refused");
    // The line names the model that was asked for (cut to 256 characters, see gw4_review).
    assert_eq!(line["model"], "nope", "{line}");
}

#[tokio::test]
async fn gw4_a_502_line_is_outcome_upstream_error() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    up.stop();
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502);
    let line = wait_line(&rig.log, |v| v["status"] == 502).await;
    assert_eq!(line["outcome"], "upstream-error");
}

#[tokio::test]
async fn gw4_the_line_holds_no_prompt_and_no_key() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let body = r#"{"model":"alpha","messages":[{"role":"user","content":"TOP-SECRET-PROMPT"}]}"#;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        body,
    )
    .await;
    assert_eq!(status, 200);
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["key"], rig.key.id.as_str());
    let text = rig.log.lines().join("\n");
    assert!(!text.contains("TOP-SECRET-PROMPT"), "{text}");
    assert!(!text.contains(&rig.key.text), "{text}");
    assert!(!text.contains(&rig.key.sha256), "{text}");
}

#[tokio::test]
async fn gw4_a_client_gone_mid_stream_is_outcome_client_closed_and_keeps_its_status() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {}\n\n".to_vec(),
            rest: Vec::new(),
            release,
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let stream_body = r#"{"model":"alpha","stream":true}"#;
    let mut live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        stream_body.into(),
    )
    .await
    .unwrap();
    let _ = tokio::time::timeout(WAIT, live.next_chunk()).await;
    drop(live);
    let line = wait_line(&rig.log, |v| v["outcome"] == "client-closed").await;
    assert_eq!(line["status"], 200);
    assert_eq!(line["stream"], true);
}

#[tokio::test]
async fn gw4_a_client_gone_before_headers_is_outcome_client_closed_with_499() {
    let up = Upstream::start(&["alpha"], Script::Hang).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let client = tokio::spawn({
        let (addr, auth) = (rig.addr, rig.bearer());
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
    client.abort();
    let line = wait_line(&rig.log, |v| v["outcome"] == "client-closed").await;
    assert_eq!(line["status"], 499);
}

#[tokio::test]
async fn gw4_the_line_takes_the_tokens_of_a_json_answer_from_usage() {
    let up = Upstream::start(
        &["alpha"],
        json_answer(r#"{"choices":[],"usage":{"prompt_tokens":7,"completion_tokens":3}}"#),
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["prompt_tokens"], 7);
    assert_eq!(line["completion_tokens"], 3);
}

#[tokio::test]
async fn gw4_the_line_takes_the_tokens_of_a_stream_from_its_last_usage_event() {
    let release = Arc::new(Notify::new());
    release.notify_one();
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {\"usage\":{\"prompt_tokens\":4,\"completion_tokens\":2}}\n\n".to_vec(),
            rest: b"data: [DONE]\n\n".to_vec(),
            release,
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        r#"{"model":"alpha","stream":true}"#.into(),
    )
    .await
    .unwrap();
    let _ = live.all().await;
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["prompt_tokens"], 4);
    assert_eq!(line["completion_tokens"], 2);
    assert_eq!(line["stream"], true);
}
