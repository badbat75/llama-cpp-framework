//! GW7b2 (ARCHITECTURE.md "Switching engines"; "The request log"; "Metrics"):
//! what the hold leaves behind: `waited_ms` in the request's line, the `waiting`
//! gauge and the `switch_wait_seconds` histogram, both by `model`. A request that
//! was held shows in all three, one that was not in none. Stub engines on
//! loopback; the bounds are injected (`Limits`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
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
const EMBEDDINGS: &str = "/v1/embeddings";
const P: &str = "pai_gateway_";
/// A model name the text format must escape.
const ODD: &str = "od\"d\\name";
const ALPHA: &[(&str, &str)] = &[("alpha", "p1")];
const BETA: &[(&str, &str)] = &[(ODD, "p2")];
const EMBED: &[(&str, &str)] = &[("embed", "p9")];
const A: &str = "llama.cpp-0000000a";
const B: &str = "llama.cpp-0000000b";
const C: &str = "llama.cpp-0000000c";
const BUCKETS: [&str; 13] = [
    "0.1", "0.25", "0.5", "1", "2.5", "5", "10", "30", "60", "120", "300", "600", "+Inf",
];

fn row(name: &str, address: SocketAddr, state: &str, models: &[(&str, &str)]) -> GatewayBackend {
    let mut row = backend(name, address, state, models);
    row.startable = true;
    row
}

async fn stopped(name: &str, models: &[(&str, &str)]) -> GatewayBackend {
    row(name, refused_address().await, "stopped", models)
}

fn limits(f: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::DESIGN;
    limits.held = 16;
    limits.hold = Duration::from_secs(900);
    f(&mut limits);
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

async fn repull(rig: &Rig, rows: Vec<GatewayBackend>) {
    rig.gateway
        .pull(&FakeSource::answering(config(&[&rig.key], rows)));
    rig.gateway.probe_round().await;
}

type Answered = JoinHandle<(u16, String)>;

fn ask_body(rig: &Rig, path: &'static str, body: Value) -> Answered {
    let (addr, auth) = (rig.addr, rig.bearer());
    tokio::spawn(async move {
        let headers = [("authorization", auth.as_str())];
        let (status, _, text) = post(addr, path, &headers, &body.to_string()).await;
        (status, text)
    })
}

fn ask(rig: &Rig, path: &'static str, model: &str) -> Answered {
    ask_body(
        rig,
        path,
        json!({"model": model, "messages": [], "input": "x"}),
    )
}

async fn done(answer: Answered) -> (u16, String) {
    tokio::time::timeout(Duration::from_secs(5), answer)
        .await
        .expect("no answer within 5 s")
        .expect("the request")
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let done = tokio::time::timeout(Duration::from_secs(3), async {
        while !ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(done.is_ok(), "{what} within 3 s");
}

async fn held(rig: &Rig, n: usize) {
    until(&format!("{n} requests held"), || rig.gateway.held() == n).await;
}

fn refuse(rig: &Rig, profile: &str) {
    let answer = json!({"epoch": 1, "closed": [], "verdicts": [
        {"profile": profile, "verdict": "refused", "key": "engine-failed", "retry_after": 41}
    ]});
    rig.gateway
        .apply_sync(Ok(answer.to_string()), Instant::now());
}

/// The request lines so far.
fn lines(rig: &Rig) -> Vec<Value> {
    rig.log
        .lines()
        .iter()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|l| l["event"] == json!("request") && l["route"] != json!("/metrics"))
        .collect()
}

async fn lines_reach(rig: &Rig, n: usize) -> Vec<Value> {
    until(&format!("{n} request lines"), || lines(rig).len() >= n).await;
    lines(rig)
}

// ---- the text ---------------------------------------------------------------

type Labels = BTreeMap<String, String>;

struct Metrics {
    types: BTreeMap<String, String>,
    samples: Vec<(String, Labels, f64)>,
}

/// Parses the text format strictly: every line is a HELP, a TYPE or a sample of
/// a family typed before it; no series twice.
fn parse(text: &str) -> Metrics {
    assert!(text.ends_with('\n'), "no final newline");
    let mut helps = BTreeSet::new();
    let mut types = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut samples = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("# HELP ") {
            let (name, _) = rest.split_once(' ').expect("HELP text");
            assert!(helps.insert(name.to_string()), "HELP twice: {name}");
        } else if let Some(rest) = line.strip_prefix("# TYPE ") {
            let (name, kind) = rest.split_once(' ').expect("TYPE word");
            assert!(["counter", "gauge", "histogram"].contains(&kind), "{line}");
            assert!(helps.contains(name), "no HELP before {line}");
            assert!(
                types.insert(name.to_string(), kind.to_string()).is_none(),
                "TYPE twice: {name}"
            );
        } else {
            let (series, value) = line.rsplit_once(' ').expect("a sample");
            let value: f64 = value.parse().unwrap_or_else(|_| panic!("value: {line}"));
            let (name, labels) = match series.split_once('{') {
                Some((name, rest)) => (name, labels(rest.strip_suffix('}').expect("}"))),
                None => (series, Labels::new()),
            };
            let family = ["_bucket", "_sum", "_count"]
                .iter()
                .find_map(|end| {
                    name.strip_suffix(end)
                        .filter(|family| types.get(*family).is_some_and(|k| k == "histogram"))
                })
                .unwrap_or(name);
            assert!(types.contains_key(family), "no TYPE before {line}");
            assert!(seen.insert(series.to_string()), "series twice: {line}");
            samples.push((name.to_string(), labels, value));
        }
    }
    Metrics { types, samples }
}

fn labels(text: &str) -> Labels {
    let mut out = Labels::new();
    let mut chars = text.chars();
    loop {
        let name: String = chars.by_ref().take_while(|c| *c != '=').collect();
        if name.is_empty() {
            return out;
        }
        assert_eq!(chars.next(), Some('"'), "{text}");
        let mut value = String::new();
        loop {
            match chars.next().expect("an end of the value") {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => value.push('\n'),
                    Some(c @ ('\\' | '"')) => value.push(c),
                    other => panic!("bad escape {other:?} in {text}"),
                },
                c => value.push(c),
            }
        }
        assert!(out.insert(name, value).is_none(), "label twice: {text}");
        if let Some(c) = chars.next() {
            assert_eq!(c, ',', "{text}");
        }
    }
}

impl Metrics {
    fn named<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a (String, Labels, f64)> {
        let name = format!("{P}{name}");
        self.samples.iter().filter(move |s| s.0 == name)
    }

    /// The sum of the samples of `name` for `model`; zero with no sample.
    fn of(&self, name: &str, model: &str) -> f64 {
        self.named(name)
            .filter(|s| s.1.get("model").map(String::as_str) == Some(model))
            .map(|s| s.2)
            .sum()
    }

    fn kind(&self, name: &str) -> Option<&str> {
        self.types.get(&format!("{P}{name}")).map(String::as_str)
    }

    /// Every sample of the hold's two families.
    fn of_the_hold(&self) -> Vec<&(String, Labels, f64)> {
        self.samples
            .iter()
            .filter(|s| {
                s.0 == format!("{P}waiting") || s.0.starts_with(&format!("{P}switch_wait_seconds"))
            })
            .collect()
    }
}

async fn metrics(rig: &Rig) -> Metrics {
    let auth = rig.bearer();
    let headers = [("authorization", auth.as_str())];
    let live = send(rig.addr, "GET", "/metrics", &headers, Vec::new())
        .await
        .expect("the scrape");
    assert_eq!(live.status, 200);
    parse(&String::from_utf8(live.all().await).expect("UTF-8"))
}

/// Scrapes until `ready`, or fails.
async fn metrics_when(rig: &Rig, what: &str, ready: impl Fn(&Metrics) -> bool) -> Metrics {
    let found = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let m = metrics(rig).await;
            if ready(&m) {
                return m;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    found.unwrap_or_else(|_| panic!("{what} within 3 s"))
}

fn waited(line: &Value) -> u64 {
    line["waited_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("no waited_ms: {line}"))
}

// ---- held -------------------------------------------------------------------

#[tokio::test]
async fn gw7b2_a_held_request_shows_in_the_line_the_gauge_and_the_histogram() {
    const STAYS: Duration = Duration::from_millis(300);
    let release = Arc::new(Notify::new());
    let engine = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let rows = vec![stopped(B, ALPHA).await, stopped(C, BETA).await];
    let rig = node(rows, limits(|_| {})).await;
    let arrived = Instant::now();
    let alpha = [ask(&rig, CHAT, "alpha"), ask(&rig, CHAT, "alpha")];
    let odd = ask(&rig, CHAT, ODD);
    held(&rig, 3).await;
    let m = metrics_when(&rig, "three waiting", |m| {
        m.of("waiting", "alpha") == 2.0 && m.of("waiting", ODD) == 1.0
    })
    .await;
    assert_eq!(m.kind("waiting"), Some("gauge"));
    for s in m.named("waiting") {
        assert_eq!(s.1.keys().collect::<Vec<_>>(), ["model"], "{:?}", s.1);
    }

    tokio::time::sleep(STAYS).await;
    repull(
        &rig,
        vec![
            row(B, engine.addr, "running", ALPHA),
            stopped(C, BETA).await,
        ],
    )
    .await;
    engine.wait_hits(2).await;
    // Let go: not waiting, though the engine has not answered yet.
    metrics_when(&rig, "alpha not waiting once let go", |m| {
        m.of("waiting", "alpha") == 0.0 && m.of("waiting", ODD) == 1.0
    })
    .await;
    release.notify_waiters();
    for request in alpha {
        assert_eq!(done(request).await.0, 200);
    }
    refuse(&rig, "p2");
    assert_eq!(done(odd).await.0, 503);
    let total = arrived.elapsed().as_millis() as u64;

    let lines = lines_reach(&rig, 3).await;
    for line in &lines {
        let ms = waited(line);
        assert!(
            ms >= STAYS.as_millis() as u64 && ms <= total,
            "of {total}: {line}"
        );
        assert!(ms <= line["ms"].as_u64().unwrap(), "{line}");
        assert!(line.get("queued_ms").is_none(), "{line}");
    }
    let sum_of = |model: &str| {
        let ms: u64 = lines
            .iter()
            .filter(|l| l["model"] == json!(model))
            .map(waited)
            .sum();
        ms as f64 / 1000.0
    };

    let m = metrics_when(&rig, "three observations", |m| {
        m.of("switch_wait_seconds_count", "alpha") == 2.0
            && m.of("switch_wait_seconds_count", ODD) == 1.0
    })
    .await;
    assert_eq!(m.kind("switch_wait_seconds"), Some("histogram"));
    for model in ["alpha", ODD] {
        let sum = m.of("switch_wait_seconds_sum", model);
        assert!(
            (sum - sum_of(model)).abs() < 0.05,
            "{model}: {sum} against {}",
            sum_of(model)
        );
        let buckets: Vec<(&str, f64)> = m
            .named("switch_wait_seconds_bucket")
            .filter(|s| s.1["model"] == model)
            .map(|s| (s.1["le"].as_str(), s.2))
            .collect();
        let les: Vec<&str> = buckets.iter().map(|b| b.0).collect();
        assert_eq!(les, BUCKETS, "{model}");
        assert!(buckets.windows(2).all(|w| w[0].1 <= w[1].1), "{buckets:?}");
        assert_eq!(buckets[0].1, 0.0, "{model}: under 0.1 s, {buckets:?}");
        assert_eq!(
            buckets.last().unwrap().1,
            m.of("switch_wait_seconds_count", model)
        );
    }
    for s in m.named("switch_wait_seconds_bucket") {
        assert_eq!(s.1.keys().collect::<Vec<_>>(), ["le", "model"], "{:?}", s.1);
    }
    for end in ["switch_wait_seconds_sum", "switch_wait_seconds_count"] {
        for s in m.named(end) {
            assert_eq!(s.1.keys().collect::<Vec<_>>(), ["model"], "{:?}", s.1);
        }
    }
    assert_eq!(m.of("waiting", "alpha") + m.of("waiting", ODD), 0.0);
}

/// How a held request ends.
#[derive(Clone, Copy, Debug)]
enum Way {
    Refused,
    TooLong,
    ClientLeaves,
    ClientLeavesItsStream,
    EngineLost,
    /// Let go with no place to take, until the hold's end.
    NoPlace,
}

#[tokio::test]
async fn gw7b2_every_way_out_of_the_hold_returns_the_gauge_to_zero_and_is_observed() {
    for way in [
        Way::Refused,
        Way::TooLong,
        Way::ClientLeaves,
        Way::ClientLeavesItsStream,
        Way::EngineLost,
        Way::NoPlace,
    ] {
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
        let lost = Upstream::start(&["alpha"], Script::Lost).await;
        let embed_row = || row(A, embed.addr, "running", EMBED);
        let rig = node(
            vec![embed_row(), stopped(B, ALPHA).await],
            limits(|l| {
                l.in_flight = 1;
                l.queue_length = 0;
                l.stream_after = Duration::from_millis(20);
                if matches!(way, Way::TooLong | Way::NoPlace) {
                    l.hold = Duration::from_millis(1500);
                }
            }),
        )
        .await;
        rig.gateway.probe_round().await;
        let stream = matches!(way, Way::ClientLeavesItsStream);
        let asked = ask_body(
            &rig,
            CHAT,
            json!({"model": "alpha", "messages": [], "stream": stream}),
        );
        held(&rig, 1).await;
        metrics_when(&rig, &format!("{way:?}: one waiting"), |m| {
            m.of("waiting", "alpha") == 1.0
        })
        .await;
        // Past the first bucket, and past the 200 of a stream.
        tokio::time::sleep(Duration::from_millis(150)).await;
        match way {
            Way::Refused => refuse(&rig, "p1"),
            Way::TooLong => {}
            Way::ClientLeaves | Way::ClientLeavesItsStream => asked.abort(),
            Way::EngineLost => {
                repull(&rig, vec![embed_row(), row(B, lost.addr, "running", ALPHA)]).await;
            }
            Way::NoPlace => {
                let busy = ask(&rig, EMBEDDINGS, "embed");
                embed.wait_hits(1).await;
                repull(&rig, vec![embed_row(), row(B, lost.addr, "running", ALPHA)]).await;
                metrics_when(&rig, "NoPlace: still waiting for its place", |m| {
                    m.of("waiting", "alpha") == 1.0
                })
                .await;
                drop(busy);
            }
        }
        held(&rig, 0).await;
        let line = {
            until(&format!("{way:?}: its line"), || {
                lines(&rig).iter().any(|l| l["model"] == json!("alpha"))
            })
            .await;
            lines(&rig)
                .into_iter()
                .find(|l| l["model"] == json!("alpha"))
                .unwrap()
        };
        assert!(waited(&line) >= 150, "{way:?}: {line}");
        let m = metrics_when(&rig, &format!("{way:?}: observed, none waiting"), |m| {
            m.of("waiting", "alpha") == 0.0 && m.of("switch_wait_seconds_count", "alpha") == 1.0
        })
        .await;
        assert!(m.of("switch_wait_seconds_sum", "alpha") >= 0.15, "{way:?}");
        release.notify_waiters();
    }
}

#[tokio::test]
async fn gw7b2_waited_ms_is_the_hold_alone_beside_the_queues_wait() {
    const QUEUED: Duration = Duration::from_millis(800);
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
    let rows = vec![
        row(A, embed.addr, "running", EMBED),
        stopped(B, ALPHA).await,
    ];
    let rig = node(rows, limits(|l| l.in_flight = 1)).await;
    rig.gateway.probe_round().await;
    let busy = ask(&rig, EMBEDDINGS, "embed");
    embed.wait_hits(1).await;
    let asked = ask(&rig, CHAT, "alpha");
    tokio::time::sleep(QUEUED).await;
    release.notify_one();
    assert_eq!(done(busy).await.0, 200);
    held(&rig, 1).await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    refuse(&rig, "p1");
    assert_eq!(done(asked).await.0, 503);
    let lines = lines_reach(&rig, 2).await;
    let line = lines.iter().find(|l| l["model"] == json!("alpha")).unwrap();
    assert!(line["queued_ms"].as_u64() >= Some(700), "{line}");
    let ms = waited(line);
    assert!((150..700).contains(&ms), "the hold alone: {line}");
}

#[tokio::test]
async fn gw7b2_first_byte_seconds_leaves_out_the_wait_and_request_seconds_does_not() {
    const STAYS: Duration = Duration::from_millis(1200);
    let engine = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 200,
            headers: vec![("Content-Type".into(), "text/event-stream".into())],
            body: b"data: [DONE]\n\n".to_vec(),
        },
    )
    .await;
    let rig = node(vec![stopped(B, ALPHA).await], limits(|_| {})).await;
    let asked = ask_body(
        &rig,
        CHAT,
        json!({"model": "alpha", "messages": [], "stream": true}),
    );
    held(&rig, 1).await;
    tokio::time::sleep(STAYS).await;
    repull(&rig, vec![row(B, engine.addr, "running", ALPHA)]).await;
    assert_eq!(done(asked).await.0, 200);
    let line = lines_reach(&rig, 1).await.remove(0);
    // The line counts from the arrival, as the client sees it.
    assert!(line["first_byte_ms"].as_u64() >= Some(1200), "{line}");
    let m = metrics_when(&rig, "the first byte observed", |m| {
        m.of("first_byte_seconds_count", "alpha") == 1.0
    })
    .await;
    assert!(m.of("request_seconds_sum", "alpha") >= 1.2);
    let first = m.of("first_byte_seconds_sum", "alpha");
    assert!((0.0..1.0).contains(&first), "with the wait in it: {first}");
}

// ---- not held ---------------------------------------------------------------

#[tokio::test]
async fn gw7b2_a_request_that_was_not_held_shows_in_none_of_the_three() {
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
    let engine = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rows = vec![
        row(A, embed.addr, "running", EMBED),
        row(B, engine.addr, "running", ALPHA),
    ];
    let rig = node(rows, limits(|l| l.in_flight = 1)).await;
    rig.gateway.probe_round().await;
    // Served at once; queued for a place and then served; unknown names.
    assert_eq!(done(ask(&rig, CHAT, "alpha")).await.0, 200);
    let busy = ask(&rig, EMBEDDINGS, "embed");
    embed.wait_hits(1).await;
    let queued = ask(&rig, CHAT, "alpha");
    tokio::time::sleep(Duration::from_millis(100)).await;
    release.notify_one();
    assert_eq!(done(busy).await.0, 200);
    assert_eq!(done(queued).await.0, 200);
    for n in 0..5 {
        assert_eq!(done(ask(&rig, CHAT, &format!("nobody-{n}"))).await.0, 404);
    }

    let lines = lines_reach(&rig, 8).await;
    for line in &lines {
        assert!(line.get("waited_ms").is_none(), "{line}");
    }
    // Sorted here: the map's own order depends on serde_json's features,
    // which a workspace build unifies across crates.
    let mut keys: Vec<&str> = lines[0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "backend",
            "client",
            "event",
            "first_byte_ms",
            "key",
            "model",
            "ms",
            "outcome",
            "retried",
            "route",
            "status",
            "stream"
        ],
        "the line as it was: {}",
        lines[0]
    );
    let m = metrics_when(&rig, "all counted", |m| {
        m.of("request_seconds_count", "alpha") == 2.0
    })
    .await;
    // The families are there, and hold nothing.
    assert_eq!(m.kind("waiting"), Some("gauge"));
    assert_eq!(m.kind("switch_wait_seconds"), Some("histogram"));
    assert!(m.of_the_hold().is_empty(), "{:?}", m.of_the_hold());
}

#[tokio::test]
async fn gw7b2_a_request_refused_as_one_too_many_was_not_held() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|l| l.held = 1)).await;
    let first = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    assert_eq!(done(ask(&rig, CHAT, "alpha")).await.0, 429);
    let over = lines_reach(&rig, 1).await.remove(0);
    assert_eq!(over["status"], 429, "{over}");
    assert!(over.get("waited_ms").is_none(), "{over}");
    metrics_when(&rig, "one waiting", |m| m.of("waiting", "alpha") == 1.0).await;
    first.abort();
    let lines = lines_reach(&rig, 2).await;
    waited(&lines[1]);
    let m = metrics_when(&rig, "none waiting", |m| {
        m.of("waiting", "alpha") == 0.0 && m.of("switch_wait_seconds_count", "alpha") >= 1.0
    })
    .await;
    assert_eq!(m.of("switch_wait_seconds_count", "alpha"), 1.0);
}
