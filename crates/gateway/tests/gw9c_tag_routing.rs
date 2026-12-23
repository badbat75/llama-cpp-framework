//! GW9c: `"model": "tag:<tag>"` (ARCHITECTURE.md, "Tags on model profiles", (6),
//! and "GW9, tags"): the tag is turned into one served name among those a
//! backend can serve now, the backend gets that name and nothing else changes,
//! and a tag never holds a request, starts or switches an engine. Stub backends
//! on loopback.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::relay::*;
use common::{backend, config, drawn, new_gateway_with, refused_address, FakeSource, Memory};
use pai_core::client::GatewayBackend;
use pai_gateway::Limits;
use serde_json::{json, Value};
use tokio::sync::Notify;

const CHAT: &str = "/v1/chat/completions";
const ROUTES: [&str; 5] = [
    CHAT,
    "/v1/completions",
    "/v1/responses",
    "/v1/embeddings",
    "/v1/rerank",
];
const A: &str = "llama.cpp-0000000a";
const B: &str = "llama.cpp-0000000b";
const STRATA: &str = "strata-00000001";

/// A row whose models are `(name, profile, tags)`.
fn row(
    name: &str,
    address: SocketAddr,
    state: &str,
    models: &[(&str, &str, &[&str])],
) -> GatewayBackend {
    let names: Vec<(&str, &str)> = models.iter().map(|(n, p, _)| (*n, *p)).collect();
    let mut row = backend(name, address, state, &names);
    for (model, (.., tags)) in row.models.iter_mut().zip(models) {
        model.tags = tags.iter().map(|t| t.to_string()).collect();
    }
    row
}

/// A stopped instance a request may start, with nothing at its address.
async fn startable(name: &str, models: &[(&str, &str, &[&str])]) -> GatewayBackend {
    let mut row = row(name, refused_address().await, "stopped", models);
    row.startable = true;
    row
}

/// A gateway over `rows`, pulled and served; nothing probed.
async fn served(rows: Vec<GatewayBackend>) -> Rig {
    let key = drawn("0000000a", 0xa1);
    let mut limits = Limits::DESIGN;
    limits.hold = Duration::from_secs(900);
    limits.close_grace = Duration::from_secs(60);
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

/// [`served`], probed until each of `ups` has answered.
async fn node(rows: Vec<GatewayBackend>, ups: &[&Upstream]) -> Rig {
    let rig = served(rows).await;
    tokio::time::timeout(WAIT, async {
        loop {
            rig.gateway.probe_round().await;
            if ups.iter().all(|up| up.probes() > 0) {
                break;
            }
        }
    })
    .await
    .expect("a probe never answered");
    rig
}

async fn up(models: &[&str]) -> Upstream {
    Upstream::start(models, json_answer("{}")).await
}

/// The listing of `(name, status)` rows.
fn statuses(models: &[(&str, &str)]) -> String {
    let data: Vec<Value> = models
        .iter()
        .map(|(id, status)| json!({"id": id, "status": {"value": status}, "source": "preset"}))
        .collect();
    json!({"object": "list", "data": data}).to_string()
}

/// One request of `body`, answered within the bound: status and body.
async fn raw(rig: &Rig, path: &str, body: &str) -> (u16, String) {
    let auth = rig.bearer();
    let (status, _, text) = tokio::time::timeout(
        Duration::from_secs(5),
        post(rig.addr, path, &[("authorization", &auth)], body),
    )
    .await
    .expect("no answer within 5 s: held");
    (status, text)
}

async fn ask(rig: &Rig, model: &str) -> (u16, String) {
    let body = json!({"model": model, "messages": [], "input": "x"}).to_string();
    raw(rig, CHAT, &body).await
}

fn code(answer: &str) -> String {
    let body: Value = serde_json::from_str(answer).unwrap_or(Value::Null);
    body["error"]["code"].as_str().unwrap_or("").to_string()
}

async fn assert_refused(rig: &Rig, model: &str, status: u16, expected: &str) {
    let (got, body) = ask(rig, model).await;
    assert_eq!(
        (got, code(&body).as_str()),
        (status, expected),
        "{model:?}: {body}"
    );
}

/// The `model` of the last request `up` received.
fn received(up: &Upstream) -> String {
    let seen = up.seen();
    let body: Value = serde_json::from_slice(&seen.last().expect("a request").body).expect("JSON");
    body["model"].as_str().expect("a model").to_string()
}

fn text(seen: &Seen) -> &str {
    std::str::from_utf8(&seen.body).expect("UTF-8")
}

fn assert_nothing_wanted(rig: &Rig) {
    let report: Value = serde_json::from_str(&rig.gateway.sync_report()).expect("a report");
    assert_eq!(report["wanted"], json!([]), "a tag makes no want: {report}");
    assert_eq!(rig.gateway.held(), 0, "a tag holds nothing");
}

/// The request lines of the log, `n` of them at least.
async fn lines(log: &Memory, n: usize) -> Vec<Value> {
    tokio::time::timeout(WAIT, async {
        loop {
            let lines: Vec<Value> = log
                .lines()
                .iter()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .filter(|v| v["event"] == "request")
                .collect();
            if lines.len() >= n {
                return lines;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the request lines were not written")
}

#[tokio::test]
async fn gw9c_the_backend_gets_the_served_name_and_otherwise_the_same_bytes() {
    let a = up(&["alpha-model"]).await;
    let rig = node(
        vec![row(
            A,
            a.addr,
            "running",
            &[("alpha-model", "p1", &["chat"])],
        )],
        &[&a],
    )
    .await;
    // (body sent, body expected): only the top-level value of `model` differs.
    let cases = [
        (
            r#"{"model":"tag:chat","messages":[],"input":"x"}"#,
            r#"{"model":"alpha-model","messages":[],"input":"x"}"#,
        ),
        (
            "{ \"meta\" : {\"model\":\"tag:chat\"},\n\t\"note\":\"\\\"model\\\": \\\"tag:chat\\\"\",\n  \"model\"  :   \"tag:chat\"  , \"input\":\"caf\\u00e9 é\" }\n",
            "{ \"meta\" : {\"model\":\"tag:chat\"},\n\t\"note\":\"\\\"model\\\": \\\"tag:chat\\\"\",\n  \"model\"  :   \"alpha-model\"  , \"input\":\"caf\\u00e9 é\" }\n",
        ),
        // An escaped value is the tag it spells, and is replaced whole.
        (
            r#"{"input":"x","model":"tag\u003ach\u0061t"}"#,
            r#"{"input":"x","model":"alpha-model"}"#,
        ),
        // A request by name is byte for byte.
        (
            r#"{ "model" : "alpha-model" , "input":"tag:chat"}"#,
            r#"{ "model" : "alpha-model" , "input":"tag:chat"}"#,
        ),
    ];
    let mut sent = 0;
    for path in ROUTES {
        for (body, expected) in cases {
            let (status, answer) = raw(&rig, path, body).await;
            assert_eq!(status, 200, "{path} {body}: {answer}");
            sent += 1;
            let seen = a.seen();
            assert_eq!(seen.len(), sent);
            let last = &seen[sent - 1];
            assert_eq!(last.path, path);
            assert_eq!(text(last), expected, "{path}");
            assert_eq!(
                last.header("content-length"),
                Some(expected.len().to_string().as_str()),
                "{path}"
            );
        }
    }
}

#[tokio::test]
async fn gw9c_a_body_the_name_cannot_be_written_into_is_refused() {
    let a = up(&["alpha"]).await;
    let rig = node(
        vec![row(A, a.addr, "running", &[("alpha", "p1", &["chat"])])],
        &[&a],
    )
    .await;
    // An escaped `model` key: by name it goes up as it is, by tag there is no span to write.
    let by_name = r#"{"mod\u0065l":"alpha"}"#;
    assert_eq!(raw(&rig, CHAT, by_name).await.0, 200);
    assert_eq!(text(&a.seen()[0]), by_name);
    for body in [
        r#"{"mod\u0065l":"tag:chat"}"#,
        r#"{"meta":{"model":"x"},"mod\u0065l":"tag:chat"}"#,
        r#"{"model":"tag:chat","model":"tag:chat"}"#,
        r#"{"model":["tag:chat"]}"#,
        r#"{"model":"tag:chat""#,
    ] {
        let (status, answer) = raw(&rig, CHAT, body).await;
        assert_eq!(
            (status, code(&answer).as_str()),
            (400, "invalid_body"),
            "{body}: {answer}"
        );
    }
    let huge = format!(
        r#"{{"model":"tag:chat","input":"{}"}}"#,
        "x".repeat(Limits::DESIGN.body_bytes)
    );
    let auth = rig.bearer();
    let live = send(
        rig.addr,
        "POST",
        CHAT,
        &[("authorization", &auth)],
        huge.into_bytes(),
    )
    .await;
    // The gateway may close before the client has written it all.
    if let Ok(live) = live {
        assert_eq!(live.status, 413);
    }
    assert_eq!(a.hits(), 1, "no refused body reached the backend");
    assert_nothing_wanted(&rig);
}

#[tokio::test]
async fn gw9c_the_retry_carries_the_same_body() {
    let a = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 503,
            headers: vec![],
            body: vec![],
        },
    )
    .await;
    let b = up(&["alpha"]).await;
    let rig = node(
        vec![
            row(A, a.addr, "running", &[("alpha", "p1", &["chat"])]),
            row(B, b.addr, "running", &[("alpha", "p1", &["chat"])]),
        ],
        &[&a, &b],
    )
    .await;
    let (status, body) = raw(&rig, CHAT, r#"{ "model": "tag:chat" }"#).await;
    assert_eq!(status, 200, "{body}");
    for up in [&a, &b] {
        assert_eq!(up.hits(), 1);
        assert_eq!(text(&up.seen()[0]), r#"{ "model": "alpha" }"#);
    }
}

#[tokio::test]
async fn gw9c_of_several_the_loaded_then_the_loading_then_the_first_by_name() {
    // (status of `alpha`, status of `zeta`, the one chosen).
    for (alpha, zeta, chosen) in [
        ("unloaded", "loaded", "zeta"),
        ("unloaded", "loading", "zeta"),
        ("loading", "sleeping", "zeta"),
        ("loading", "loaded", "zeta"),
        ("loaded", "loading", "alpha"),
        ("loaded", "loaded", "alpha"),
        ("sleeping", "loaded", "alpha"),
        ("unloaded", "unloaded", "alpha"),
    ] {
        // The first by instance name holds `zeta`: the instance's name decides nothing.
        let a = up(&[]).await;
        a.set_listing(&statuses(&[("zeta", zeta)]));
        let b = up(&[]).await;
        b.set_listing(&statuses(&[("alpha", alpha)]));
        let rig = node(
            vec![
                row(A, a.addr, "running", &[("zeta", "p1", &["chat"])]),
                row(B, b.addr, "running", &[("alpha", "p2", &["x", "chat"])]),
            ],
            &[&a, &b],
        )
        .await;
        // The same answer from turn to turn: load is not weighed between names.
        for turn in 1..=3 {
            let (status, body) = ask(&rig, "tag:chat").await;
            assert_eq!(status, 200, "{alpha}/{zeta}: {body}");
            let hit = if chosen == "zeta" { &a } else { &b };
            assert_eq!(hit.hits(), turn, "alpha {alpha}, zeta {zeta}: {chosen}");
            assert_eq!(received(hit), chosen);
        }
    }
}

#[tokio::test]
async fn gw9c_a_dead_strata_engine_is_chosen_last_and_only_when_alone() {
    let dead = up(&["alpha"]).await;
    let healthy = up(&[]).await;
    healthy.set_listing(&statuses(&[("zeta", "unloaded")]));
    let rows = vec![
        row(
            STRATA,
            dead.addr,
            "running",
            &[("alpha", "p1", &["chat", "big"])],
        ),
        row(A, healthy.addr, "running", &[("zeta", "p2", &["chat"])]),
    ];
    let rig = node(rows, &[&dead, &healthy]).await;
    dead.set_listing(r#"{"object":"list","data":[]}"#);
    rig.gateway.probe_round().await;
    rig.gateway.probe_round().await;
    let (status, body) = ask(&rig, "tag:chat").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!((healthy.hits(), dead.hits()), (1, 0));
    // By name it would still be sent its request: so it is by its own tag.
    let (status, body) = ask(&rig, "tag:big").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(dead.hits(), 1);
    assert_eq!(received(&dead), "alpha");
}

#[tokio::test]
async fn gw9c_the_running_engine_of_two_answers_and_none_is_ever_started() {
    let b = up(&["zeta"]).await;
    let mut stopped = startable(A, &[("alpha", "p1", &["chat"])]).await;
    stopped.group = Some("g".into());
    let mut running = row(B, b.addr, "running", &[("zeta", "p2", &["chat"])]);
    running.group = Some("g".into());
    let rig = node(vec![stopped.clone(), running.clone()], &[&b]).await;
    let (status, body) = ask(&rig, "tag:chat").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(received(&b), "zeta");

    // A key's refusal comes first, for a tag that exists and one that does not.
    for model in ["tag:chat", "tag:none"] {
        let body = json!({"model": model}).to_string();
        for headers in [&[][..], &[("authorization", "Bearer pai_wrong")][..]] {
            let (status, _, answer) = post(rig.addr, CHAT, headers, &body).await;
            assert_eq!(
                (status, code(&answer).as_str()),
                (401, "invalid_api_key"),
                "{model}: {answer}"
            );
        }
    }

    // Closed for a switch: at once, and no want.
    let closed = json!({"epoch": 1, "closed": [B], "verdicts": []}).to_string();
    rig.gateway.apply_sync(Ok(closed), Instant::now());
    assert_refused(&rig, "tag:chat", 503, "model_unavailable").await;
    assert_nothing_wanted(&rig);
    let open = json!({"epoch": 2, "closed": [], "verdicts": []}).to_string();
    rig.gateway.apply_sync(Ok(open), Instant::now());

    // Only the startable one left, then the other on its way up, down or failed.
    let gone = refused_address().await;
    for state in [
        None,
        Some("starting"),
        Some("stopping"),
        Some("stopped"),
        Some("failed"),
        // Running and not probed yet.
        Some("running"),
    ] {
        let mut rows = vec![stopped.clone()];
        if let Some(state) = state {
            rows.push(row(B, gone, state, &[("zeta", "p2", &["chat"])]));
        }
        rig.gateway
            .pull(&FakeSource::answering(config(&[&rig.key], rows)));
        assert_refused(&rig, "tag:chat", 503, "model_unavailable").await;
        assert_nothing_wanted(&rig);
    }
    // Probed and down: the same.
    rig.gateway.probe_round().await;
    assert_refused(&rig, "tag:chat", 503, "model_unavailable").await;
    assert_nothing_wanted(&rig);
}

#[tokio::test]
async fn gw9c_a_tag_no_name_carries_is_404() {
    let a = up(&["alpha"]).await;
    let b = up(&["alpha"]).await;
    let mut unmarked = startable("llama.cpp-0000000c", &[("gamma", "p3", &["stopped-only"])]).await;
    unmarked.startable = false;
    let rig = node(
        vec![
            // The balance serves `alpha` under the first by name's profile.
            row(A, a.addr, "running", &[("alpha", "p1", &["chat"])]),
            row(B, b.addr, "running", &[("alpha", "p2", &["shadowed"])]),
            unmarked,
        ],
        &[&a, &b],
    )
    .await;
    let asked = [
        "tag:none",
        "tag:",
        "TAG:chat",
        "Tag:chat",
        "tag:Chat",
        "tag:chat ",
        "tag:cha",
        "tag:alpha",
        "tag:stopped-only",
        "tag:shadowed",
    ];
    for model in asked {
        assert_refused(&rig, model, 404, "model_not_found").await;
    }
    assert_eq!((a.hits(), b.hits()), (0, 0));
    assert_nothing_wanted(&rig);
    // An unresolved tag: `model` as it was asked and no `tag`.
    let written = lines(&rig.log, asked.len()).await;
    for (line, model) in written.iter().zip(asked) {
        assert_eq!(line["model"], model, "{line}");
        assert!(line.get("tag").is_none(), "{line}");
    }
    // The control: the tag the served profile has does answer.
    let (status, body) = ask(&rig, "tag:chat").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(a.hits(), 1);
}

#[tokio::test]
async fn gw9c_the_log_has_the_served_name_and_the_tag_and_the_metrics_the_name_alone() {
    let a = up(&["alpha"]).await;
    let long = "t".repeat(300);
    let tags: &[&str] = &["chat", &long];
    let rig = node(
        vec![row(A, a.addr, "running", &[("alpha", "p1", tags)])],
        &[&a],
    )
    .await;
    for model in ["tag:chat", &format!("tag:{long}"), "alpha"] {
        let (status, body) = ask(&rig, model).await;
        assert_eq!(status, 200, "{model}: {body}");
    }
    assert_refused(&rig, "tag:none", 404, "model_not_found").await;
    let written = lines(&rig.log, 4).await;
    let got: Vec<(&Value, Option<&Value>)> = written
        .iter()
        .map(|line| (&line["model"], line.get("tag")))
        .collect();
    let (alpha, chat, cut) = (json!("alpha"), json!("chat"), json!("t".repeat(256)));
    let none = json!("tag:none");
    assert_eq!(
        got,
        [
            (&alpha, Some(&chat)),
            (&alpha, Some(&cut)),
            (&alpha, None),
            (&none, None)
        ]
    );
    let auth = rig.bearer();
    let live = send(
        rig.addr,
        "GET",
        "/metrics",
        &[("authorization", &auth)],
        vec![],
    )
    .await
    .expect("the metrics");
    let metrics = String::from_utf8(live.all().await).expect("UTF-8");
    let requests = |model: &str| -> f64 {
        metrics
            .lines()
            .filter(|line| line.contains("requests_total{"))
            .filter(|line| line.contains(&format!("model=\"{model}\"")))
            .filter_map(|line| line.rsplit(' ').next()?.parse::<f64>().ok())
            .sum()
    };
    assert_eq!((requests("alpha"), requests("")), (3.0, 1.0), "{metrics}");
    assert!(!metrics.contains("tag:"), "{metrics}");
    assert!(!metrics.contains("tag=\""), "{metrics}");
}

#[tokio::test]
async fn gw9c_a_tag_and_its_name_share_the_balance_and_the_conversation() {
    let (a, b) = (up(&["alpha"]).await, up(&["alpha"]).await);
    let rig = node(
        vec![
            row(A, a.addr, "running", &[("alpha", "p1", &["chat"])]),
            row(B, b.addr, "running", &[("alpha", "p1", &["chat"])]),
        ],
        &[&a, &b],
    )
    .await;
    let turn = |model: &str, first: &str, n: usize| {
        let mut messages = vec![json!({"role": "user", "content": first})];
        for i in 1..n {
            messages.push(json!({"role": "assistant", "content": format!("a{i}")}));
            messages.push(json!({"role": "user", "content": format!("u{i}")}));
        }
        json!({"model": model, "messages": messages}).to_string()
    };
    for (model, first, n, hits) in [
        ("tag:chat", "one", 1, (1, 0)),
        // Another conversation by tag takes the other backend, as by name.
        ("tag:chat", "two", 1, (1, 1)),
        // Each continued by name, then by tag, stays where it began.
        ("alpha", "two", 2, (1, 2)),
        ("tag:chat", "two", 3, (1, 3)),
        ("alpha", "one", 2, (2, 3)),
    ] {
        let (status, body) = raw(&rig, CHAT, &turn(model, first, n)).await;
        assert_eq!(status, 200, "{model} {first} {n}: {body}");
        assert_eq!((a.hits(), b.hits()), hits, "{model} {first} turn {n}");
    }
}

#[tokio::test]
async fn gw9c_the_client_reads_back_the_engines_own_answer_streams_included() {
    let whole = r#"{ "model" : "the-engines-own-name" , "choices":[]}"#;
    let a = Upstream::start(&["alpha"], json_answer(whole)).await;
    let rig = node(
        vec![row(A, a.addr, "running", &[("alpha", "p1", &["chat"])])],
        &[&a],
    )
    .await;
    let (status, body) = ask(&rig, "tag:chat").await;
    assert_eq!((status, body.as_str()), (200, whole));

    let first = b"data: {\"model\":\"the-engines-own-name\"}\n\n".to_vec();
    let rest = b"data: [DONE]\n\n".to_vec();
    let release = Arc::new(Notify::new());
    release.notify_one();
    a.set(Script::Stream {
        first: first.clone(),
        rest: rest.clone(),
        release,
    });
    let auth = rig.bearer();
    let body = br#"{"model":"tag:chat","stream":true}"#.to_vec();
    let live = send(rig.addr, "POST", CHAT, &[("authorization", &auth)], body)
        .await
        .expect("the stream");
    assert_eq!(live.status, 200);
    assert_eq!(live.all().await, [first, rest].concat());
    assert_eq!(text(&a.seen()[1]), r#"{"model":"alpha","stream":true}"#);
}

#[tokio::test]
async fn gw9c_the_tag_is_resolved_once_and_the_retry_keeps_the_name() {
    let (a, b, c) = (up(&["alpha"]).await, up(&[]).await, up(&["zeta"]).await);
    b.set_listing(&statuses(&[("alpha", "unloaded")]));
    let rig = node(
        vec![
            row(A, a.addr, "running", &[("alpha", "p1", &["chat"])]),
            row(B, b.addr, "running", &[("alpha", "p1", &["chat"])]),
            row(
                "llama.cpp-0000000c",
                c.addr,
                "running",
                &[("zeta", "p2", &["chat"])],
            ),
        ],
        &[&a, &b, &c],
    )
    .await;
    // `alpha` on A wins by name; A then refuses, which leaves `alpha` only unloaded:
    // resolving again would now give the loaded `zeta`.
    a.stop();
    tokio::time::timeout(WAIT, async {
        while tokio::net::TcpStream::connect(a.addr).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("A never closed");
    let (status, body) = ask(&rig, "tag:chat").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!((b.hits(), c.hits()), (1, 0));
    assert_eq!(received(&b), "alpha");
    let line = &lines(&rig.log, 1).await[0];
    assert_eq!(
        (&line["model"], &line["tag"], &line["retried"]),
        (&json!("alpha"), &json!("chat"), &json!(true))
    );
}

#[tokio::test]
async fn gw9c_a_names_rank_is_the_best_of_the_backends_it_would_be_served_by() {
    // (profile of B's `alpha`, the name chosen): B's is loaded, `zeta` is loading.
    for (profile, chosen) in [("p1", "alpha"), ("p2", "zeta")] {
        let (a, b, c) = (up(&[]).await, up(&["alpha"]).await, up(&[]).await);
        a.set_listing(&statuses(&[("alpha", "unloaded")]));
        c.set_listing(&statuses(&[("zeta", "loading")]));
        let rig = node(
            vec![
                row(A, a.addr, "running", &[("alpha", "p1", &["chat"])]),
                row(B, b.addr, "running", &[("alpha", profile, &["chat"])]),
                row(
                    "llama.cpp-0000000c",
                    c.addr,
                    "running",
                    &[("zeta", "p3", &["chat"])],
                ),
            ],
            &[&a, &b, &c],
        )
        .await;
        let (status, body) = ask(&rig, "tag:chat").await;
        assert_eq!(status, 200, "{profile}: {body}");
        let hit = if chosen == "alpha" { &b } else { &c };
        assert_eq!(hit.hits(), 1, "B's alpha under {profile}: {chosen}");
        assert_eq!(received(hit), chosen);
    }
}
