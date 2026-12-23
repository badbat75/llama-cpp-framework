//! SH7 (ARCHITECTURE.md, "The history of the engines' speeds, and the live
//! charts", (5)): the request line carries the source's `engine_version` and
//! `settings`, fixed with `config` when the backend is picked.

mod common;

use std::sync::Arc;

use common::relay::*;
use common::*;
use pai_core::client::GatewayBackend;
use serde_json::{json, Value};
use tokio::sync::Notify;

const CHAT: &str = "/v1/chat/completions";
const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;
const USAGE: &str = r#"{"usage":{"prompt_tokens":4,"completion_tokens":9}}"#;

fn row(up: &Upstream, version: Option<&str>, settings: Option<&str>) -> GatewayBackend {
    let mut row = backend("llm", up.addr, "running", &[("alpha", "p1")]);
    row.engine_version = version.map(str::to_string);
    row.models[0].settings = settings.map(str::to_string);
    row
}

fn pull(rig: &Rig, row: GatewayBackend) {
    rig.gateway
        .pull(&FakeSource::answering(config(&[&rig.key], vec![row])));
}

async fn alpha(up: &Upstream, version: Option<&str>, settings: Option<&str>) -> Rig {
    let rig = rig(&[("llm", up, &[("alpha", "p1")][..])], None).await;
    pull(&rig, row(up, version, settings));
    rig.gateway.probe_round().await;
    rig
}

/// The first request's line, waited for.
async fn line(rig: &Rig) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let found = rig
            .log
            .lines()
            .iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v["event"] == "request");
        if let Some(line) = found {
            return line;
        }
        assert!(tokio::time::Instant::now() < deadline, "no line");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn sh7_the_line_carries_the_engine_version_and_the_settings() {
    let up = Upstream::start(&["alpha"], json_answer(USAGE)).await;
    let rig = alpha(&up, Some("0.5.1"), Some("1111aaaa")).await;
    let auth = rig.bearer();
    let status = post(rig.addr, CHAT, &[("authorization", &auth)], ALPHA)
        .await
        .0;
    assert_eq!(status, 200);
    let line = line(&rig).await;
    assert_eq!(
        json!([line["engine_version"], line["settings"]]),
        json!(["0.5.1", "1111aaaa"]),
        "{line}"
    );
}

#[tokio::test]
async fn sh7_a_source_that_says_neither_logs_neither() {
    let up = Upstream::start(&["alpha"], json_answer(USAGE)).await;
    let rig = alpha(&up, None, None).await;
    let auth = rig.bearer();
    post(rig.addr, CHAT, &[("authorization", &auth)], ALPHA).await;
    let line = line(&rig).await;
    assert!(line.get("engine_version").is_none(), "{line}");
    assert!(line.get("settings").is_none(), "{line}");
}

#[tokio::test]
async fn sh7_a_restart_while_the_answer_runs_keeps_what_was_picked() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: USAGE.as_bytes().to_vec(),
        },
    )
    .await;
    let rig = alpha(&up, Some("0.5.1"), Some("1111aaaa")).await;
    let (addr, auth) = (rig.addr, rig.bearer());
    let asked =
        tokio::spawn(async move { post(addr, CHAT, &[("authorization", &auth)], ALPHA).await.0 });
    up.wait_hits(1).await;
    pull(&rig, row(&up, Some("0.5.2"), Some("2222bbbb")));
    release.notify_one();
    assert_eq!(asked.await.expect("the request"), 200);
    let line = line(&rig).await;
    assert_eq!(line["engine_version"], "0.5.1", "{line}");
    assert_eq!(line["settings"], "1111aaaa", "{line}");
}
