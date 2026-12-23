//! GW7b1 (ARCHITECTURE.md "Switching engines", "Keeping the client"): a streaming
//! request held while the engines switch is answered 200 and kept alive with
//! comments; from then on a failure is an event. Stub engines on loopback; the
//! paces are injected (`Limits`), so nothing waits the design's figures.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::relay::*;
use common::{backend, config, drawn, new_gateway_with, refused_address, FakeSource};
use pai_core::client::GatewayBackend;
use pai_gateway::Limits;
use serde_json::{json, Value};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

const CHAT: &str = "/v1/chat/completions";
const COMMENT: &str = ": waiting\n\n";
const ALPHA: &[(&str, &str)] = &[("alpha", "p1")];
const A: &str = "llama.cpp-0000000a";
const B: &str = "llama.cpp-0000000b";
/// The longest a test waits for a head or a chunk.
const SOON: Duration = Duration::from_secs(3);

fn row(name: &str, up: &Upstream, state: &str) -> GatewayBackend {
    let mut row = backend(name, up.addr, state, ALPHA);
    row.startable = true;
    row
}

async fn stopped(name: &str) -> GatewayBackend {
    let mut row = backend(name, refused_address().await, "stopped", ALPHA);
    row.startable = true;
    row
}

/// The design's limits with the comments' paces injected.
fn paced(after_ms: u64, every_ms: u64) -> Limits {
    let mut limits = Limits::DESIGN;
    limits.stream_after = Duration::from_millis(after_ms);
    limits.comment_every = Duration::from_millis(every_ms);
    limits
}

async fn node(rows: Vec<GatewayBackend>, limits: Limits) -> Rig {
    let key = drawn("0000000a", 0xa1);
    let (gateway, log) = new_gateway_with(limits);
    let gateway = Arc::new(gateway);
    gateway.pull(&FakeSource::answering(config(&[&key], rows)));
    let addr = serve_router(gateway.clone()).await;
    Rig {
        key,
        log,
        gateway,
        addr,
    }
}

/// The engines are up: a new pull of `rows`, then one round of probes.
async fn up(rig: &Rig, rows: Vec<GatewayBackend>) {
    rig.gateway
        .pull(&FakeSource::answering(config(&[&rig.key], rows)));
    rig.gateway.probe_round().await;
}

fn streaming() -> Value {
    json!({"model": "alpha", "messages": [], "stream": true})
}

/// The request in its own task: it ends when the answer's head is in.
fn ask(rig: &Rig, path: &'static str, body: Value) -> JoinHandle<Live> {
    let (addr, auth) = (rig.addr, rig.bearer());
    tokio::spawn(async move {
        let headers = [("authorization", auth.as_str())];
        send(addr, "POST", path, &headers, body.to_string().into_bytes())
            .await
            .expect("the request failed")
    })
}

async fn head(asked: JoinHandle<Live>) -> Live {
    tokio::time::timeout(SOON, asked)
        .await
        .expect("no answer head within 3 s")
        .expect("the request")
}

async fn chunk(live: &mut Live) -> String {
    let data = tokio::time::timeout(SOON, live.next_chunk())
        .await
        .expect("no chunk within 3 s")
        .expect("the body ended")
        .expect("the body failed");
    String::from_utf8(data.to_vec()).expect("UTF-8")
}

/// A held streaming request with its first comment in.
async fn waiting(rig: &Rig) -> Live {
    let mut live = head(ask(rig, CHAT, streaming())).await;
    assert_eq!(live.status, 200);
    assert_eq!(chunk(&mut live).await, COMMENT);
    live
}

/// The rest of the body, without the comments it starts with.
async fn after_comments(live: Live) -> String {
    let text = String::from_utf8(live.all().await).expect("UTF-8");
    let mut rest = text.as_str();
    while let Some(next) = rest.strip_prefix(COMMENT) {
        rest = next;
    }
    rest.to_string()
}

/// The body ends with one `data:` event on one line and nothing else: its `error`.
async fn error_event(live: Live) -> Value {
    let rest = after_comments(live).await;
    let data = rest
        .strip_prefix("data: ")
        .and_then(|r| r.strip_suffix("\n\n"))
        .unwrap_or_else(|| panic!("not one event and the end: {rest:?}"));
    assert!(!data.contains('\n'), "more than one line: {rest:?}");
    let value: Value = serde_json::from_str(data).expect("a JSON event");
    value["error"].clone()
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let done = tokio::time::timeout(SOON, async {
        while !ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(done.is_ok(), "{what} within 3 s");
}

fn report(rig: &Rig) -> Value {
    serde_json::from_str(&rig.gateway.sync_report()).expect("a JSON report")
}

fn refuse(rig: &Rig) {
    let answer = json!({"epoch": 1, "closed": [], "verdicts": [
        {"profile": "p1", "verdict": "refused", "key": "engine-failed", "retry_after": 41}
    ]});
    rig.gateway
        .apply_sync(Ok(answer.to_string()), Instant::now());
}

/// The one request line of the log, once written.
async fn line(rig: &Rig) -> Value {
    let found = || {
        rig.log
            .lines()
            .iter()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|l| l["route"] == json!(CHAT))
    };
    until("the request's line", || found().is_some()).await;
    found().unwrap()
}

fn outcome(line: &Value) -> (Option<u64>, Option<&str>) {
    (line["status"].as_u64(), line["outcome"].as_str())
}

#[test]
fn gw7b1_the_designs_paces_are_a_200_after_10_s_and_a_comment_each_15_s() {
    assert_eq!(Limits::DESIGN.stream_after, Duration::from_secs(10));
    assert_eq!(Limits::DESIGN.comment_every, Duration::from_secs(15));
}

#[tokio::test]
async fn gw7b1_a_held_stream_is_200_after_the_wait_with_a_comment_at_once() {
    let rig = node(vec![stopped(B).await], paced(300, 60_000)).await;
    let asked = Instant::now();
    let live = waiting(&rig).await;
    let waited = asked.elapsed();
    assert!(waited >= Duration::from_millis(300), "early: {waited:?}");
    let header = |name: &str| live.headers.get(name).and_then(|v| v.to_str().ok());
    assert_eq!(header("content-type"), Some("text/event-stream"));
    assert_eq!(header("cache-control"), Some("no-store"));
    assert_eq!(header("retry-after"), None);
    assert_eq!(rig.gateway.held(), 1, "still held");
}

#[tokio::test]
async fn gw7b1_the_wait_before_the_200_counts_from_the_arrival() {
    let release = Arc::new(Notify::new());
    let embed = Upstream::start(
        &["embed"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let mut limits = paced(1000, 60_000);
    limits.in_flight = 1;
    let embeds = backend(A, embed.addr, "running", &[("embed", "p9")]);
    let rig = node(vec![embeds, stopped(B).await], limits).await;
    rig.gateway.probe_round().await;
    let busy = ask(
        &rig,
        "/v1/embeddings",
        json!({"model": "embed", "input": "x"}),
    );
    embed.wait_hits(1).await;
    // Most of the wait passes in the queue for a place, before the hold begins.
    let arrived = Instant::now();
    let asked = ask(&rig, CHAT, streaming());
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(rig.gateway.held(), 0, "queued, not held yet");
    release.notify_one();
    assert_eq!(head(busy).await.status, 200);
    assert_eq!(head(asked).await.status, 200);
    let waited = arrived.elapsed();
    assert!(
        waited >= Duration::from_millis(1000) && waited < Duration::from_millis(1500),
        "from the arrival: {waited:?}"
    );
}

#[tokio::test]
async fn gw7b1_the_comments_keep_their_pace() {
    let rig = node(vec![stopped(B).await], paced(20, 250)).await;
    let mut live = waiting(&rig).await;
    let first = Instant::now();
    assert_eq!(chunk(&mut live).await, COMMENT);
    assert_eq!(chunk(&mut live).await, COMMENT);
    let two = first.elapsed();
    assert!(two >= Duration::from_millis(400), "too fast: {two:?}");
}

#[tokio::test]
async fn gw7b1_every_streaming_completion_route_is_kept_alive() {
    let rig = node(vec![stopped(B).await], paced(20, 60_000)).await;
    for path in [CHAT, "/v1/completions", "/v1/responses"] {
        let mut live = head(ask(&rig, path, streaming())).await;
        assert_eq!(live.status, 200, "{path}");
        assert_eq!(chunk(&mut live).await, COMMENT, "{path}");
    }
}

#[tokio::test]
async fn gw7b1_any_other_held_request_gets_nothing_until_its_answer() {
    let rig = node(vec![stopped(B).await], paced(20, 20)).await;
    let cases = [
        (CHAT, json!({"model": "alpha"})),
        (CHAT, json!({"model": "alpha", "stream": false})),
        (CHAT, json!({"model": "alpha", "stream": "true"})),
        ("/v1/embeddings", streaming()),
        ("/v1/rerank", streaming()),
    ];
    let asked: Vec<_> = cases.into_iter().map(|(p, b)| ask(&rig, p, b)).collect();
    until("all held", || rig.gateway.held() == 5).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let early: Vec<bool> = asked.iter().map(JoinHandle::is_finished).collect();
    assert_eq!(early, [false; 5], "a head before the answer");
    refuse(&rig);
    for request in asked {
        assert_eq!(head(request).await.status, 503);
    }
}

#[tokio::test]
async fn gw7b1_a_stream_refused_within_the_wait_keeps_its_status_and_retry_after() {
    let rig = node(vec![stopped(B).await], paced(60_000, 60_000)).await;
    let asked = ask(&rig, CHAT, streaming());
    until("held", || rig.gateway.held() == 1).await;
    refuse(&rig);
    let live = head(asked).await;
    assert_eq!(live.status, 503);
    assert_eq!(live.headers["retry-after"], "41");
    assert_eq!(live.headers["content-type"], "application/json");
}

#[tokio::test]
async fn gw7b1_a_refusal_after_the_200_is_one_event_and_the_end() {
    let rig = node(vec![stopped(B).await], paced(20, 60_000)).await;
    let live = waiting(&rig).await;
    refuse(&rig);
    let error = error_event(live).await;
    assert_eq!(error["code"], "engine_failed", "{error}");
    assert_eq!(error["type"], "unavailable_error", "{error}");
    assert!(error["message"].is_string(), "{error}");
    assert_eq!(outcome(&line(&rig).await), (Some(200), Some("refused")));
    assert_eq!(rig.gateway.held(), 0);
    assert_eq!(report(&rig)["wanted"], json!([]));
}

#[tokio::test]
async fn gw7b1_the_end_of_the_hold_after_the_200_is_an_engine_busy_event() {
    let mut limits = paced(20, 60_000);
    limits.hold = Duration::from_millis(400);
    let rig = node(vec![stopped(B).await], limits).await;
    let error = error_event(waiting(&rig).await).await;
    assert_eq!(error["code"], "engine_busy", "{error}");
    assert_eq!(
        outcome(&line(&rig).await),
        (Some(200), Some("wait-timeout"))
    );
    assert_eq!(rig.gateway.held(), 0);
}

#[tokio::test]
async fn gw7b1_served_after_the_wait_the_stream_is_the_engines_byte_for_byte() {
    const FIRST: &str = ": ping\n\ndata: {\"a\":1}\r\n\r\n";
    const REST: &str = "data: {\"usage\":{\"prompt_tokens\":7}}\n\ndata: [DONE]\n\n";
    let release = Arc::new(Notify::new());
    let engine = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: FIRST.into(),
            rest: REST.into(),
            release: release.clone(),
        },
    )
    .await;
    let rig = node(vec![stopped(B).await], paced(20, 50)).await;
    let mut live = waiting(&rig).await;
    // The comments are no first byte: the engine's comes this much later.
    tokio::time::sleep(Duration::from_millis(300)).await;
    up(&rig, vec![row(B, &engine, "running")]).await;
    let mut got = chunk(&mut live).await;
    while got == COMMENT {
        got = chunk(&mut live).await;
    }
    while got.len() < FIRST.len() {
        got.push_str(&chunk(&mut live).await);
    }
    assert_eq!(got, FIRST);
    // Several paces: nothing is put between the engine's bytes.
    let more = tokio::time::timeout(Duration::from_millis(200), live.next_chunk()).await;
    assert!(more.is_err(), "after the engine's first byte: {more:?}");
    release.notify_one();
    assert_eq!(String::from_utf8(live.all().await).unwrap(), REST);
    let line = line(&rig).await;
    assert_eq!(outcome(&line), (Some(200), Some("done")), "{line}");
    assert_eq!(line["backend"], B, "{line}");
    assert_eq!(line["prompt_tokens"], 7, "{line}");
    assert!(line["first_byte_ms"].as_u64() >= Some(300), "{line}");
}

#[tokio::test]
async fn gw7b1_comments_go_on_until_the_engines_head_and_its_400_is_one_event() {
    // Over several lines: the event carries it on one.
    let body = "{\n  \"error\": {\n    \"code\": 400,\n    \"message\": \"too long\",\n    \"type\": \"exceed_context_size_error\"\n  }\n}";
    let release = Arc::new(Notify::new());
    let engine = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 400,
            body: body.into(),
        },
    )
    .await;
    let rig = node(vec![stopped(B).await], paced(20, 50)).await;
    let mut live = waiting(&rig).await;
    up(&rig, vec![row(B, &engine, "running")]).await;
    engine.wait_hits(1).await;
    // The engine has the request and has said nothing yet.
    let asked = Instant::now();
    while asked.elapsed() < Duration::from_millis(300) {
        assert_eq!(chunk(&mut live).await, COMMENT);
    }
    release.notify_one();
    let expected: Value = serde_json::from_str(body).unwrap();
    assert_eq!(error_event(live).await, expected["error"]);
    assert_eq!(outcome(&line(&rig).await), (Some(200), Some("refused")));
}

#[tokio::test]
async fn gw7b1_an_answer_that_is_no_200_stream_is_upstream_failed_unless_it_names_an_error() {
    let answer = |status: u16, kind: &str, body: String| Script::Answer {
        status,
        headers: vec![("Content-Type".into(), kind.into())],
        body: body.into_bytes(),
    };
    let huge = json!({"error": {"message": "x".repeat(1024 * 1024)}}).to_string();
    let json = "application/json";
    let cases = [
        ("no JSON", answer(500, "text/plain", "boom".into())),
        ("no error", answer(500, json, r#"{"detail":"boom"}"#.into())),
        ("over 1 MiB", answer(500, json, huge)),
        (
            "200, no stream",
            answer(200, json, r#"{"choices":[]}"#.into()),
        ),
        ("no answer", Script::Lost),
        (
            "a stream lost before its first byte",
            Script::Raw(
                b"HTTP/1.1 200 X\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n"
                    .to_vec(),
            ),
        ),
    ];
    for (what, script) in cases {
        let engine = Upstream::start(&["alpha"], script).await;
        let rig = node(vec![stopped(B).await], paced(20, 60_000)).await;
        let live = waiting(&rig).await;
        up(&rig, vec![row(B, &engine, "running")]).await;
        let error = error_event(live).await;
        assert_eq!(error["code"], "upstream_failed", "{what}: {error}");
        assert_eq!(error["type"], "server_error", "{what}: {error}");
        let line = line(&rig).await;
        assert_eq!(
            outcome(&line),
            (Some(200), Some("upstream-error")),
            "{what}: {line}"
        );
    }
}

#[tokio::test]
async fn gw7b1_the_comments_are_no_first_byte_so_the_one_retry_still_runs() {
    let lost = Upstream::start(&["alpha"], Script::Lost).await;
    let good = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 200,
            headers: vec![("Content-Type".into(), "text/event-stream".into())],
            body: b"data: [DONE]\n\n".to_vec(),
        },
    )
    .await;
    let rig = node(vec![stopped(A).await, stopped(B).await], paced(20, 60_000)).await;
    let live = waiting(&rig).await;
    // Both rows come with one pull and are probed in one round.
    up(
        &rig,
        vec![row(A, &lost, "running"), row(B, &good, "running")],
    )
    .await;
    assert_eq!(after_comments(live).await, "data: [DONE]\n\n");
    assert_eq!(good.hits(), 1);
    assert_eq!(lost.hits(), 1, "the first try");
}

#[tokio::test]
async fn gw7b1_a_client_that_leaves_during_the_comments_ends_its_want() {
    let rig = node(vec![stopped(B).await], paced(20, 50)).await;
    let live = waiting(&rig).await;
    assert_eq!(report(&rig)["wanted"][0]["profile"], "p1");
    drop(live);
    until("no request held", || rig.gateway.held() == 0).await;
    assert_eq!(report(&rig)["wanted"], json!([]));
    assert_eq!(
        outcome(&line(&rig).await),
        (Some(200), Some("client-closed"))
    );
}

#[tokio::test]
async fn gw7b1_a_client_that_leaves_before_the_engines_head_closes_the_engine() {
    let engine = Upstream::start(&["alpha"], Script::Hang).await;
    let rig = node(vec![stopped(B).await], paced(20, 50)).await;
    let live = waiting(&rig).await;
    up(&rig, vec![row(B, &engine, "running")]).await;
    engine.wait_hits(1).await;
    assert_eq!(report(&rig)["in_flight"][B], 1, "no head yet");
    drop(live);
    let gone = tokio::time::timeout(SOON, engine.gone.notified()).await;
    assert!(gone.is_ok(), "the engine's connection stayed open");
    until("nothing in flight", || {
        report(&rig)["in_flight"][B].as_u64().unwrap_or(0) == 0
    })
    .await;
}

#[tokio::test]
async fn gw7b1_a_request_let_go_before_the_wait_ends_gets_the_engines_own_answer() {
    let release = Arc::new(Notify::new());
    let engine = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 400,
            body: b"{\"error\":{}}".to_vec(),
        },
    )
    .await;
    let rig = node(vec![stopped(B).await], paced(500, 20)).await;
    let arrived = Instant::now();
    let asked = ask(&rig, CHAT, streaming());
    until("held", || rig.gateway.held() == 1).await;
    up(&rig, vec![row(B, &engine, "running")]).await;
    engine.wait_hits(1).await;
    assert!(
        arrived.elapsed() < Duration::from_millis(500),
        "let go late"
    );
    // Past the wait: the engine has the request and has said nothing yet.
    tokio::time::sleep_until((arrived + Duration::from_millis(700)).into()).await;
    assert!(!asked.is_finished(), "a head before the engine's");
    release.notify_one();
    let live = head(asked).await;
    assert_eq!(live.status, 400);
    assert_eq!(live.all().await, b"{\"error\":{}}");
}

#[tokio::test]
async fn gw7b1_a_stream_that_is_not_held_is_relayed_as_the_engine_answers() {
    let release = Arc::new(Notify::new());
    let engine = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 400,
            body: b"{\"error\":{}}".to_vec(),
        },
    )
    .await;
    let rig = node(vec![row(B, &engine, "running")], paced(20, 20)).await;
    rig.gateway.probe_round().await;
    let asked = ask(&rig, CHAT, streaming());
    engine.wait_hits(1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!asked.is_finished(), "a head before the engine's");
    release.notify_one();
    let live = head(asked).await;
    assert_eq!(live.status, 400);
    assert_eq!(live.all().await, b"{\"error\":{}}");
}
