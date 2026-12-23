//! SH2 (ARCHITECTURE.md, "The history of the engines' speeds, and the live charts",
//! (2) "The line" and "`config`"): the request line gains `config`, `prompt_n`,
//! `prompt_ms`, `cache_n`, `predicted_n`, `predicted_ms`, each when known.

mod common;

use std::sync::Arc;

use common::relay::*;
use common::*;
use pai_core::client::GatewayBackend;
use serde_json::{json, Value};
use tokio::sync::Notify;

const CHAT: &str = "/v1/chat/completions";
const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;
const CFG_A: &str = "aaaaaaaa";
const CFG_B: &str = "bbbbbbbb";
const TIMINGS: [&str; 5] = [
    "prompt_n",
    "prompt_ms",
    "cache_n",
    "predicted_n",
    "predicted_ms",
];
const TIMED: &str = r#"{"usage":{"prompt_tokens":15,"completion_tokens":21},"timings":{"prompt_n":10,"prompt_ms":100.5,"cache_n":5,"predicted_n":21,"predicted_ms":400.0,"predicted_per_second":50.0,"draft_n":8}}"#;

/// `up`'s row serving each `(name, config)`.
fn row(name: &str, up: &Upstream, models: &[(&str, Option<&str>)]) -> GatewayBackend {
    let names: Vec<(&str, &str)> = models.iter().map(|(n, _)| (*n, "p1")).collect();
    let mut row = backend(name, up.addr, "running", &names);
    for (model, (_, config)) in row.models.iter_mut().zip(models) {
        model.config = config.map(str::to_string);
    }
    row
}

/// The gateway pulls `rows`, under the rig's key.
fn pull(rig: &Rig, rows: Vec<GatewayBackend>) {
    rig.gateway
        .pull(&FakeSource::answering(config(&[&rig.key], rows)));
}

/// A rig of one upstream `llm` serving `alpha` under `config`.
async fn alpha(up: &Upstream, config: Option<&str>) -> Rig {
    let rig = rig(&[("llm", up, &[("alpha", "p1")][..])], None).await;
    pull(&rig, vec![row("llm", up, &[("alpha", config)])]);
    rig.gateway.probe_round().await;
    rig
}

fn request_lines(rig: &Rig) -> Vec<Value> {
    rig.log
        .lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["event"] == "request")
        .collect()
}

/// The request line number `n` (from 0), waited for: a line is written when its
/// guard drops, a moment after the client has the body.
async fn line(rig: &Rig, n: usize) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if let Some(line) = request_lines(rig).get(n) {
            return line.clone();
        }
        assert!(tokio::time::Instant::now() < deadline, "no line {n}");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

async fn chat(rig: &Rig, body: &str) -> u16 {
    post(rig.addr, CHAT, &[("authorization", &rig.bearer())], body)
        .await
        .0
}

/// The line's `config` and five timings, `null` for an absent one.
fn facts(line: &Value) -> Value {
    let mut out = json!({ "config": line["config"] });
    for key in TIMINGS {
        out[key] = line[key].clone();
    }
    out
}

fn timed_facts(config: &str) -> Value {
    json!({"config": config, "prompt_n": 10, "prompt_ms": 100.5, "cache_n": 5,
           "predicted_n": 21, "predicted_ms": 400.0})
}

#[tokio::test]
async fn sh2_a_whole_answers_timings_and_config_are_in_its_line() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED)).await;
    let rig = alpha(&up, Some(CFG_A)).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    assert_eq!(facts(&line(&rig, 0).await), timed_facts(CFG_A));
}

#[tokio::test]
async fn sh2_a_streamed_answers_timings_and_config_are_in_its_line() {
    let body = format!(
        "data: {{\"choices\":[{{\"delta\":{{\"content\":\"x\"}}}}]}}\n\ndata: {TIMED}\n\ndata: [DONE]\n\n"
    );
    let up = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 200,
            headers: vec![("Content-Type".into(), "text/event-stream".into())],
            body: body.into_bytes(),
        },
    )
    .await;
    let rig = alpha(&up, Some(CFG_A)).await;
    let stream = r#"{"model":"alpha","stream":true,"messages":[]}"#;
    assert_eq!(chat(&rig, stream).await, 200);
    let line = line(&rig, 0).await;
    assert_eq!(line["stream"], true, "{line}");
    assert_eq!(facts(&line), timed_facts(CFG_A));
}

#[tokio::test]
async fn sh2_usage_alone_gives_the_config_and_no_timing() {
    let usage = r#"{"usage":{"prompt_tokens":4,"completion_tokens":9}}"#;
    let up = Upstream::start(&["alpha"], json_answer(usage)).await;
    let rig = alpha(&up, Some(CFG_A)).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let line = line(&rig, 0).await;
    assert_eq!(line["config"], CFG_A, "{line}");
    for key in TIMINGS {
        assert!(line.get(key).is_none(), "{key} without timings: {line}");
    }
}

#[tokio::test]
async fn sh2_a_float_count_a_negative_count_and_a_negative_time_are_absent() {
    let bad = r#"{"timings":{"prompt_n":5.0,"prompt_ms":-1.0,"cache_n":-3,"predicted_n":7,"predicted_ms":-0.5}}"#;
    let up = Upstream::start(&["alpha"], json_answer(bad)).await;
    let rig = alpha(&up, Some(CFG_A)).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let first = line(&rig, 0).await;
    assert_eq!(first["predicted_n"], 7, "the good count stays: {first}");
    for key in ["prompt_n", "prompt_ms", "cache_n", "predicted_ms"] {
        assert!(first.get(key).is_none(), "{key} logged: {first}");
    }
    // Zero is not below zero: it is a value the engine named.
    up.set(json_answer(r#"{"timings":{"prompt_n":0,"prompt_ms":0.0}}"#));
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let second = line(&rig, 1).await;
    assert_eq!(second["prompt_n"], 0, "{second}");
    assert_eq!(second["prompt_ms"].as_f64(), Some(0.0), "{second}");
}

#[tokio::test]
async fn sh2_a_source_without_config_logs_the_timings_and_no_config() {
    let up = Upstream::start(&["alpha"], json_answer(TIMED)).await;
    let rig = alpha(&up, None).await;
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let line = line(&rig, 0).await;
    assert_eq!(line["prompt_n"], 10, "{line}");
    assert!(line.get("config").is_none(), "{line}");
}

/// The configuration is fixed when the backend is picked: while the answer runs the
/// Shadow is renamed, and another takes its old name.
#[tokio::test]
async fn sh2_a_shadow_renamed_while_its_answer_runs_keeps_its_id() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: TIMED.as_bytes().to_vec(),
        },
    )
    .await;
    let rig = alpha(&up, Some(CFG_A)).await;
    let (addr, auth) = (rig.addr, rig.bearer());
    let asked =
        tokio::spawn(async move { post(addr, CHAT, &[("authorization", &auth)], ALPHA).await.0 });
    up.wait_hits(1).await;
    pull(
        &rig,
        vec![row(
            "llm",
            &up,
            &[("renamed", Some(CFG_A)), ("alpha", Some(CFG_B))],
        )],
    );
    release.notify_one();
    assert_eq!(asked.await.expect("the request"), 200);
    assert_eq!(line(&rig, 0).await["config"], CFG_A);
}

/// Two backends `a` and `b` serving `alpha` under their own configurations.
async fn pair(a: &Upstream, b: &Upstream) -> Rig {
    let members = [
        ("a", a, &[("alpha", "p1")][..]),
        ("b", b, &[("alpha", "p1")][..]),
    ];
    let rig = rig(&members, None).await;
    pull(
        &rig,
        vec![
            row("a", a, &[("alpha", Some(CFG_A))]),
            row("b", b, &[("alpha", Some(CFG_B))]),
        ],
    );
    rig.gateway.probe_round().await;
    rig
}

#[tokio::test]
async fn sh2_a_retry_logs_the_config_of_the_backend_that_answered() {
    let a = Upstream::start(&["alpha"], json_answer(TIMED)).await;
    let b = Upstream::start(&["alpha"], json_answer(TIMED)).await;
    let rig = pair(&a, &b).await;
    a.stop();
    assert_eq!(chat(&rig, ALPHA).await, 200);
    let line = line(&rig, 0).await;
    assert_eq!(line["retried"], true, "{line}");
    assert_eq!(line["backend"], "b", "{line}");
    assert_eq!(line["config"], CFG_B, "{line}");
}

/// The first try's 503 is the answer sent when the second is lost: the line's
/// backend is the first again, and so is its configuration.
#[tokio::test]
async fn sh2_a_given_up_retry_logs_the_config_of_the_line_s_backend() {
    let a = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 503,
            headers: vec![],
            body: b"{}".to_vec(),
        },
    )
    .await;
    let b = Upstream::start(&["alpha"], Script::Lost).await;
    let rig = pair(&a, &b).await;
    assert_eq!(chat(&rig, ALPHA).await, 503);
    let line = line(&rig, 0).await;
    assert_eq!(line["retried"], true, "{line}");
    assert_eq!(line["backend"], "a", "{line}");
    assert_eq!(line["config"], CFG_A, "{line}");
}

#[tokio::test]
async fn sh2_the_line_holds_no_new_text_and_metrics_hold_no_config() {
    let answer = r#"{"choices":[{"message":{"content":"SECRET-ANSWER"}}],"timings":{"prompt_n":10,"prompt_ms":1.0,"cache_n":0,"predicted_n":2,"predicted_ms":2.0,"note":"SECRET-NOTE"}}"#;
    let up = Upstream::start(&["alpha"], json_answer(answer)).await;
    let rig = alpha(&up, Some(CFG_A)).await;
    let asked = r#"{"model":"alpha","messages":[{"role":"user","content":"SECRET-PROMPT"}]}"#;
    assert_eq!(chat(&rig, asked).await, 200);
    let line = line(&rig, 0).await;
    let allowed = [
        "event",
        "route",
        "status",
        "outcome",
        "ms",
        "user_agent",
        "key",
        "client",
        "model",
        "backend",
        "retried",
        "stream",
        "first_byte_ms",
        "prompt_tokens",
        "completion_tokens",
        "config",
        "prompt_n",
        "prompt_ms",
        "cache_n",
        "predicted_n",
        "predicted_ms",
    ];
    for key in line.as_object().expect("an object").keys() {
        assert!(allowed.contains(&key.as_str()), "a new field {key}: {line}");
    }
    assert_eq!(line["config"], CFG_A, "{line}");
    let text = line.to_string();
    for secret in ["SECRET", rig.key.text.as_str()] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    let scrape = send(
        rig.addr,
        "GET",
        "/metrics",
        &[("authorization", &rig.bearer())],
        vec![],
    )
    .await
    .expect("the scrape");
    let metrics = String::from_utf8_lossy(&scrape.all().await).into_owned();
    assert!(
        metrics.contains("pai_gateway_prompt_seconds_total"),
        "{metrics}"
    );
    assert!(
        !metrics.contains(CFG_A) && !metrics.contains("config=\""),
        "{metrics}"
    );
}

/// An event that already names all five timings, as an engine that sends them per token does.
fn timed_event() -> String {
    format!("data: {TIMED}\n\n")
}

/// `config` and no timing, on a line of an answer that did not reach its end.
fn assert_cut(line: &Value) {
    assert_ne!(line["outcome"], "done", "{line}");
    assert_eq!(line["config"], CFG_A, "{line}");
    for key in TIMINGS {
        assert!(line.get(key).is_none(), "{key} of a cut answer: {line}");
    }
}

#[tokio::test]
async fn sh2_an_answer_the_client_cancels_logs_its_config_and_no_timing() {
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: timed_event().into_bytes(),
            rest: vec![],
            release: Arc::new(Notify::new()),
        },
    )
    .await;
    let rig = alpha(&up, Some(CFG_A)).await;
    let mut live = send(
        rig.addr,
        "POST",
        CHAT,
        &[("authorization", &rig.bearer())],
        br#"{"model":"alpha","stream":true,"messages":[]}"#.to_vec(),
    )
    .await
    .expect("the request");
    live.next_chunk().await.expect("a chunk").expect("data");
    drop(live);
    assert_cut(&line(&rig, 0).await);
}

#[tokio::test]
async fn sh2_an_answer_the_engine_cuts_logs_its_config_and_no_timing() {
    // A chunked body closed before its last chunk.
    let event = timed_event();
    let raw = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
         Transfer-Encoding: chunked\r\n\r\n{:x}\r\n{event}\r\n",
        event.len()
    );
    let up = Upstream::start(&["alpha"], Script::Raw(raw.into_bytes())).await;
    let rig = alpha(&up, Some(CFG_A)).await;
    let mut live = send(
        rig.addr,
        "POST",
        CHAT,
        &[("authorization", &rig.bearer())],
        br#"{"model":"alpha","stream":true,"messages":[]}"#.to_vec(),
    )
    .await
    .expect("the request");
    while let Some(Ok(_)) = live.next_chunk().await {}
    assert_cut(&line(&rig, 0).await);
}
