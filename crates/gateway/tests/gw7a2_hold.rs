//! GW7a2 (ARCHITECTURE.md "Switching engines", "In the gateway"): a request for a
//! model only an engine that is not serving could answer is held, its profile
//! wanted, while the manager switches. Stub backends on loopback; the clocks are
//! injected (`apply_sync`'s instant, `Limits`), so nothing waits the design's
//! figures.

mod common;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::relay::*;
use common::{backend, config, drawn, new_gateway_with, refused_address, FakeSource};
use pai_core::client::{ClientError, GatewayBackend, GatewayConfig};
use pai_gateway::run::{drive, Cadence};
use pai_gateway::{Limits, Source};
use serde_json::{json, Value};
use tokio::sync::{oneshot, Notify};
use tokio::task::JoinHandle;

const CHAT: &str = "/v1/chat/completions";
const EMBEDDINGS: &str = "/v1/embeddings";
const ALPHA: &[(&str, &str)] = &[("alpha", "p1")];
const BETA: &[(&str, &str)] = &[("beta", "p2")];
const EMBED: &[(&str, &str)] = &[("embed", "p9")];
const A: &str = "llama.cpp-0000000a";
const B: &str = "llama.cpp-0000000b";
const C: &str = "llama.cpp-0000000c";

fn row(
    name: &str,
    address: SocketAddr,
    state: &str,
    startable: bool,
    models: &[(&str, &str)],
) -> GatewayBackend {
    let mut row = backend(name, address, state, models);
    row.startable = startable;
    row
}

/// A stopped instance a request may start, with nothing at its address.
async fn stopped(name: &str, models: &[(&str, &str)]) -> GatewayBackend {
    row(name, refused_address().await, "stopped", true, models)
}

fn limits(f: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::DESIGN;
    limits.held = 16;
    limits.hold = Duration::from_secs(900);
    limits.close_grace = Duration::from_secs(60);
    limits.manager_silence = Duration::from_secs(15);
    f(&mut limits);
    limits
}

/// A gateway over `rows`, pulled and served; nothing probed.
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

/// A new pull of `rows`, then one round of probes.
async fn repull(rig: &Rig, rows: Vec<GatewayBackend>) {
    rig.gateway
        .pull(&FakeSource::answering(config(&[&rig.key], rows)));
    rig.gateway.probe_round().await;
}

type Answered = JoinHandle<(u16, Option<String>, String)>;

/// A request for `model`: its status, `Retry-After` and body.
fn ask(rig: &Rig, path: &'static str, model: &str) -> Answered {
    let (addr, auth) = (rig.addr, rig.bearer());
    let body = json!({"model": model, "messages": [], "input": "x"}).to_string();
    tokio::spawn(async move {
        let (status, headers, text) = post(addr, path, &[("authorization", &auth)], &body).await;
        let retry = headers
            .get("retry-after")
            .map(|v| v.to_str().unwrap().to_string());
        (status, retry, text)
    })
}

async fn done(answer: Answered) -> (u16, Option<String>, String) {
    tokio::time::timeout(Duration::from_secs(5), answer)
        .await
        .expect("no answer within 5 s")
        .expect("the request")
}

fn assert_refused(got: (u16, Option<String>, String), status: u16, code: &str, retry: &str) {
    let body: Value = serde_json::from_str(&got.2).unwrap_or(Value::Null);
    assert_eq!(
        (got.0, body["error"]["code"].as_str(), got.1.as_deref()),
        (status, Some(code), Some(retry)),
        "{}",
        got.2
    );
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

fn report(rig: &Rig) -> Value {
    serde_json::from_str(&rig.gateway.sync_report()).expect("a JSON report")
}

/// The profiles a report wants.
fn wanted(report: &Value) -> Vec<String> {
    let mut profiles: Vec<String> = report["wanted"]
        .as_array()
        .expect("wanted")
        .iter()
        .map(|w| w["profile"].as_str().expect("a profile").to_string())
        .collect();
    profiles.sort();
    profiles
}

/// An answer closing `closed`, with `verdicts` as `(profile, verdict, key, retry_after)`.
fn answer(closed: &[&str], verdicts: &[(&str, &str, Option<&str>, u64)]) -> String {
    let verdicts: Vec<Value> = verdicts
        .iter()
        .map(|(profile, verdict, key, retry)| {
            let retry = key.map(|_| *retry);
            json!({"profile": profile, "verdict": verdict, "key": key, "retry_after": retry})
        })
        .collect();
    json!({"epoch": 1, "closed": closed, "verdicts": verdicts}).to_string()
}

fn sync(rig: &Rig, text: String) {
    rig.gateway.apply_sync(Ok(text), Instant::now());
}

async fn listed(rig: &Rig) -> Vec<String> {
    let auth = rig.bearer();
    let live = send(
        rig.addr,
        "GET",
        "/v1/models",
        &[("authorization", &auth)],
        Vec::new(),
    )
    .await
    .expect("the list");
    let body: Value = serde_json::from_slice(&live.all().await).expect("JSON");
    body["data"]
        .as_array()
        .expect("data")
        .iter()
        .map(|m| m["id"].as_str().expect("an id").to_string())
        .collect()
}

#[test]
fn gw7a2_the_designs_bounds_are_16_held_15_minutes_5_seconds_and_256_more_connections() {
    let design = Limits::DESIGN;
    assert_eq!(design.held, 16);
    assert_eq!(design.hold, Duration::from_secs(15 * 60));
    assert_eq!(design.close_grace, Duration::from_secs(5));
    assert_eq!(design.manager_silence, Duration::from_secs(15));
    assert_eq!(design.connections, 32 + 256 + 256 + 32);
}

#[tokio::test]
async fn gw7a2_ten_waiters_of_one_key_make_one_want_that_ends_with_the_last() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|_| {})).await;
    let mut waiters: Vec<Answered> = (0..10).map(|_| ask(&rig, CHAT, "alpha")).collect();
    held(&rig, 10).await;
    let one = json!([{"profile": "p1", "key_id": "0000000a"}]);
    let now = report(&rig);
    assert_eq!(now["wanted"], one, "{now}");
    assert_eq!(now["in_flight"][B].as_u64().unwrap_or(0), 0, "{now}");
    assert_eq!(now["queued"], json!(0), "{now}");

    let last = waiters.pop().unwrap();
    waiters.iter().for_each(JoinHandle::abort);
    held(&rig, 1).await;
    assert_eq!(report(&rig)["wanted"], one);
    last.abort();
    held(&rig, 0).await;
    assert_eq!(report(&rig)["wanted"], json!([]));
}

#[tokio::test]
async fn gw7a2_a_keyless_want_names_no_key() {
    let (gateway, log) = new_gateway_with(limits(|_| {}));
    let gateway = Arc::new(gateway);
    let mut open: GatewayConfig = config(&[], vec![stopped(B, ALPHA).await]);
    open.keyless = true;
    gateway.pull(&FakeSource::answering(open));
    let addr = serve_router(gateway.clone()).await;
    let rig = Rig {
        key: drawn("0000000a", 0xa1),
        log,
        gateway,
        addr,
    };
    let waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    let now = report(&rig);
    assert_eq!(wanted(&now), ["p1"], "{now}");
    assert!(now["wanted"][0]["key_id"].is_null(), "{now}");
    waiter.abort();
}

#[tokio::test]
async fn gw7a2_a_held_request_gives_its_place_back() {
    let embed = Upstream::start(&["embed"], json_answer("{}")).await;
    let rows = vec![
        stopped(B, ALPHA).await,
        row(C, embed.addr, "running", false, EMBED),
    ];
    let rig = node(
        rows,
        limits(|l| {
            l.in_flight = 1;
            l.queue_length = 0;
        }),
    )
    .await;
    rig.gateway.probe_round().await;
    let waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    let got = done(ask(&rig, EMBEDDINGS, "embed")).await;
    assert_eq!(got.0, 200, "{}", got.2);
    assert_eq!(rig.gateway.held(), 1);
    waiter.abort();
}

#[tokio::test]
async fn gw7a2_let_go_it_waits_for_a_place_with_no_ticket_and_no_queue_wait() {
    let release = Arc::new(Notify::new());
    let gated = Script::Gated {
        release: release.clone(),
        status: 200,
        body: b"{}".to_vec(),
    };
    let embed = Upstream::start(&["embed"], gated).await;
    let engine = Upstream::start(&["alpha"], json_answer("{}")).await;
    let embed_row = || row(C, embed.addr, "running", false, EMBED);
    let rig = node(
        vec![stopped(B, ALPHA).await, embed_row()],
        limits(|l| {
            l.in_flight = 1;
            l.queue_length = 0;
            l.queue_wait = Duration::from_millis(20);
        }),
    )
    .await;
    rig.gateway.probe_round().await;
    let mut waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    let busy = ask(&rig, EMBEDDINGS, "embed");
    embed.wait_hits(1).await;

    repull(
        &rig,
        vec![row(B, engine.addr, "running", true, ALPHA), embed_row()],
    )
    .await;
    // Longer than the queue's wait: neither a 429 nor an answer.
    let early = tokio::time::timeout(Duration::from_millis(200), &mut waiter).await;
    assert!(early.is_err(), "answered with no place: {early:?}");
    assert_eq!(engine.hits(), 0);
    assert_eq!(wanted(&report(&rig)), ["p1"], "wanted until it has a place");

    release.notify_one();
    assert_eq!(done(busy).await.0, 200);
    let got = done(waiter).await;
    assert_eq!(got.0, 200, "{}", got.2);
    assert_eq!(engine.hits(), 1);
    held(&rig, 0).await;
    assert_eq!(report(&rig)["wanted"], json!([]));
}

#[tokio::test]
async fn gw7a2_one_more_than_the_held_bound_is_429_too_many_waiting() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|l| l.held = 2)).await;
    let first = ask(&rig, CHAT, "alpha");
    let second = ask(&rig, CHAT, "alpha");
    held(&rig, 2).await;
    let over = done(ask(&rig, CHAT, "alpha")).await;
    assert_refused(over, 429, "too_many_waiting", "30");
    assert_eq!(rig.gateway.held(), 2);
    first.abort();
    held(&rig, 1).await;
    let next = ask(&rig, CHAT, "alpha");
    held(&rig, 2).await;
    second.abort();
    next.abort();
}

#[tokio::test]
async fn gw7a2_a_burst_on_a_backend_closed_for_a_moment_is_served_whole() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rows = || vec![row(A, up.addr, "running", true, ALPHA)];
    let rig = node(rows(), limits(|_| {})).await;
    rig.gateway.probe_round().await;
    sync(&rig, answer(&[A], &[]));
    let burst: Vec<Answered> = (0..20).map(|_| ask(&rig, CHAT, "alpha")).collect();
    held(&rig, 20).await;
    assert_eq!(up.hits(), 0);
    let now = report(&rig);
    assert_eq!(wanted(&now), ["p1"], "{now}");
    assert_eq!(now["in_flight"][A].as_u64().unwrap_or(0), 0, "{now}");

    sync(&rig, answer(&[], &[]));
    repull(&rig, rows()).await;
    for request in burst {
        let got = done(request).await;
        assert_eq!(got.0, 200, "{}", got.2);
    }
}

#[tokio::test]
async fn gw7a2_a_close_keeps_the_place_for_its_grace_and_no_longer() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let embed = Upstream::start(&["embed"], json_answer("{}")).await;
    for (grace, kept) in [
        (Duration::from_secs(60), true),
        (Duration::from_millis(50), false),
    ] {
        let rows = vec![
            row(A, up.addr, "running", true, ALPHA),
            row(C, embed.addr, "running", false, EMBED),
        ];
        let rig = node(
            rows,
            limits(|l| {
                l.in_flight = 1;
                l.queue_length = 0;
                l.close_grace = grace;
            }),
        )
        .await;
        rig.gateway.probe_round().await;
        sync(&rig, answer(&[A], &[]));
        let waiter = ask(&rig, CHAT, "alpha");
        held(&rig, 1).await;
        if kept {
            let got = done(ask(&rig, EMBEDDINGS, "embed")).await;
            assert_refused(got, 429, "too_many_requests", "1");
        } else {
            let freed = tokio::time::timeout(Duration::from_secs(3), async {
                while done(ask(&rig, EMBEDDINGS, "embed")).await.0 != 200 {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await;
            assert!(freed.is_ok(), "the place was never given back");
            assert_eq!(rig.gateway.held(), 1);
        }
        waiter.abort();
    }
}

#[tokio::test]
async fn gw7a2_a_request_held_too_long_is_503_engine_busy() {
    let rig = node(
        vec![stopped(B, ALPHA).await],
        limits(|l| l.hold = Duration::from_millis(100)),
    )
    .await;
    let got = done(ask(&rig, CHAT, "alpha")).await;
    assert_refused(got, 503, "engine_busy", "30");
    assert_eq!(rig.gateway.held(), 0);
    assert_eq!(report(&rig)["wanted"], json!([]));
    until("the request's line", || {
        rig.log
            .lines()
            .iter()
            .any(|l| l.contains(r#""outcome":"wait-timeout""#))
    })
    .await;
}

#[tokio::test]
async fn gw7a2_held_again_it_keeps_the_clock_of_its_arrival() {
    const HOLD: Duration = Duration::from_secs(2);
    let release = Arc::new(Notify::new());
    let gated = Script::Gated {
        release: release.clone(),
        status: 200,
        body: b"{}".to_vec(),
    };
    let embed = Upstream::start(&["embed"], gated).await;
    let engine = Upstream::start(&["alpha"], json_answer("{}")).await;
    let embed_row = || row(C, embed.addr, "running", false, EMBED);
    let rig = node(
        vec![stopped(B, ALPHA).await, embed_row()],
        limits(|l| {
            l.in_flight = 1;
            l.queue_length = 0;
            l.hold = HOLD;
        }),
    )
    .await;
    rig.gateway.probe_round().await;
    let arrived = Instant::now();
    let waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    let busy = ask(&rig, EMBEDDINGS, "embed");
    embed.wait_hits(1).await;
    // Most of the hold passes before its engine comes up: a clock started again
    // would end a whole hold after this.
    tokio::time::sleep_until((arrived + Duration::from_millis(1400)).into()).await;
    repull(
        &rig,
        vec![row(B, engine.addr, "running", true, ALPHA), embed_row()],
    )
    .await;
    // Closed again while the only place is still taken.
    sync(&rig, answer(&[B], &[]));
    release.notify_one();
    assert_eq!(done(busy).await.0, 200);

    let got = done(waiter).await;
    let waited = arrived.elapsed();
    assert_refused(got, 503, "engine_busy", "30");
    assert!(
        waited >= HOLD && waited < Duration::from_millis(3000),
        "from the arrival: {waited:?}"
    );
    assert_eq!(engine.hits(), 0);
}

#[tokio::test]
async fn gw7a2_a_request_arriving_with_the_manager_long_silent_waits_no_longer_than_that() {
    const SILENCE: Duration = Duration::from_millis(300);
    let rig = node(
        vec![stopped(B, ALPHA).await],
        limits(|l| l.manager_silence = SILENCE),
    )
    .await;
    // The last good answer is 20 s old and every call since has failed.
    let now = Instant::now();
    let good = now
        .checked_sub(Duration::from_secs(20))
        .expect("an instant 20 s back");
    rig.gateway.apply_sync(Ok(answer(&[], &[])), good);
    rig.gateway.apply_sync(Err(ClientError::Unavailable), now);

    let arrived = Instant::now();
    let got = done(ask(&rig, CHAT, "alpha")).await;
    let waited = arrived.elapsed();
    assert_refused(got, 503, "model_unavailable", "30");
    assert!(waited >= SILENCE, "held first, not refused: {waited:?}");
    assert_eq!(rig.gateway.held(), 0);
    assert_eq!(report(&rig)["wanted"], json!([]));
}

#[tokio::test]
async fn gw7a2_a_refusal_answered_before_a_request_came_does_not_refuse_it() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|_| {})).await;
    sync(
        &rig,
        answer(&[], &[("p1", "refused", Some("engine-failed"), 41)]),
    );
    let mut waiter = ask(&rig, CHAT, "alpha");
    let early = tokio::time::timeout(Duration::from_millis(200), &mut waiter).await;
    assert!(early.is_err(), "held, not refused at once: {early:?}");
    assert_eq!(rig.gateway.held(), 1);
    assert_eq!(wanted(&report(&rig)), ["p1"]);
    waiter.abort();
}

/// One running engine whose probes go unanswered, with a short probe bound.
async fn starting_silent() -> (Upstream, Rig) {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    up.set_listing(SILENT);
    let key = drawn("0000000a", 0xa1);
    let (gateway, log) = new_gateway_with(limits(|_| {}));
    let gateway = Arc::new(gateway.with_probe_bound(Duration::from_millis(100)));
    let rows = vec![row(A, up.addr, "running", true, ALPHA)];
    gateway.pull(&FakeSource::answering(config(&[&key], rows)));
    let addr = serve_router(gateway.clone()).await;
    let rig = Rig {
        key,
        log,
        gateway,
        addr,
    };
    (up, rig)
}

#[tokio::test]
async fn gw7a2_one_probe_that_times_out_keeps_the_waiters_for_the_next() {
    let (up, rig) = starting_silent().await;
    let mut waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    rig.gateway.probe_round().await;
    let early = tokio::time::timeout(Duration::from_millis(200), &mut waiter).await;
    assert!(early.is_err(), "held after one timeout: {early:?}");
    assert_eq!(rig.gateway.held(), 1);
    assert_eq!(wanted(&report(&rig)), ["p1"]);

    up.set_listing(r#"{"data":[{"id":"alpha","source":"preset","status":{"value":"loaded"}}]}"#);
    rig.gateway.probe_round().await;
    let got = done(waiter).await;
    assert_eq!(got.0, 200, "{}", got.2);
}

#[tokio::test]
async fn gw7a2_the_second_probe_that_times_out_is_503_for_the_waiters() {
    let (up, rig) = starting_silent().await;
    let mut waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    rig.gateway.probe_round().await;
    let early = tokio::time::timeout(Duration::from_millis(200), &mut waiter).await;
    assert!(early.is_err(), "held after one timeout: {early:?}");
    rig.gateway.probe_round().await;
    let got = done(waiter).await;
    assert_eq!(got.0, 503, "{}", got.2);
    assert!(got.2.contains("model_unavailable"), "{}", got.2);
    assert_eq!(up.hits(), 0);
}

#[tokio::test]
async fn gw7a2_a_refused_probe_is_503_for_the_waiters_at_once() {
    let rows = vec![row(A, refused_address().await, "running", true, ALPHA)];
    let rig = node(rows, limits(|_| {})).await;
    let waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    rig.gateway.probe_round().await;
    let got = done(waiter).await;
    assert_eq!(got.0, 503, "{}", got.2);
    assert!(got.2.contains("model_unavailable"), "{}", got.2);
}

#[tokio::test]
async fn gw7a2_each_refusal_is_its_503_for_the_profile_it_names() {
    for (key, code) in [
        ("engine-failed", "engine_failed"),
        ("engine-cooling", "engine_cooling"),
        ("engine-not-startable", "engine_not_startable"),
        ("a-key-from-a-later-manager", "model_unavailable"),
    ] {
        let rows = vec![stopped(B, ALPHA).await, stopped(C, BETA).await];
        let rig = node(rows, limits(|_| {})).await;
        let mut alpha = ask(&rig, CHAT, "alpha");
        let beta = ask(&rig, CHAT, "beta");
        held(&rig, 2).await;
        assert_eq!(wanted(&report(&rig)), ["p1", "p2"]);

        sync(&rig, answer(&[], &[("p1", "wait", None, 0)]));
        let early = tokio::time::timeout(Duration::from_millis(50), &mut alpha).await;
        assert!(early.is_err(), "wait is held: {early:?}");

        sync(&rig, answer(&[], &[("p1", "refused", Some(key), 41)]));
        assert_refused(done(alpha).await, 503, code, "41");
        held(&rig, 1).await;
        assert_eq!(wanted(&report(&rig)), ["p2"], "{key}");
        beta.abort();
    }
}

#[tokio::test]
async fn gw7a2_an_engine_on_its_way_or_startable_holds_and_serves_once_up() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    for (state, startable) in [
        ("starting", false),
        ("stopping", false),
        ("stopped", true),
        ("failed", true),
        // Running and not probed yet.
        ("running", false),
    ] {
        let hits = up.hits();
        let rig = node(
            vec![row(A, up.addr, state, startable, ALPHA)],
            limits(|_| {}),
        )
        .await;
        let waiter = ask(&rig, CHAT, "alpha");
        held(&rig, 1).await;
        assert_eq!(wanted(&report(&rig)), ["p1"], "{state}");
        assert_eq!(listed(&rig).await, ["alpha"], "{state}");
        assert_eq!(up.hits(), hits, "{state}");

        repull(&rig, vec![row(A, up.addr, "running", startable, ALPHA)]).await;
        let got = done(waiter).await;
        assert_eq!(got.0, 200, "{state}: {}", got.2);
        held(&rig, 0).await;
        assert_eq!(report(&rig)["wanted"], json!([]), "{state}");
    }
}

#[tokio::test]
async fn gw7a2_the_first_row_by_name_gives_the_wanted_profile() {
    let rows = vec![
        stopped(C, &[("alpha", "p3")]).await,
        stopped(B, ALPHA).await,
    ];
    let rig = node(rows, limits(|_| {})).await;
    let waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    assert_eq!(wanted(&report(&rig)), ["p1"]);
    waiter.abort();
}

#[tokio::test]
async fn gw7a2_a_running_engine_is_preferred_to_a_stopped_twin() {
    let release = Arc::new(Notify::new());
    let gated = Script::Gated {
        release: release.clone(),
        status: 200,
        body: b"{}".to_vec(),
    };
    let up = Upstream::start(&["alpha"], gated).await;
    let dead = Upstream::start(&["beta"], json_answer("{}")).await;
    dead.set_listing(r#"{"object":"list","data":[]}"#);
    let rows = vec![
        stopped(A, ALPHA).await,
        row(B, up.addr, "running", true, ALPHA),
        stopped(C, BETA).await,
        row("strata-0000000d", dead.addr, "running", true, BETA),
    ];
    let rig = node(rows, limits(|_| {})).await;
    rig.gateway.probe_round().await;
    let first = ask(&rig, CHAT, "alpha");
    let second = ask(&rig, CHAT, "alpha");
    up.wait_hits(2).await;
    let fallback = done(ask(&rig, CHAT, "beta")).await;
    assert_eq!(fallback.0, 200, "the dead engine first: {}", fallback.2);
    assert_eq!(dead.hits(), 1);
    assert_eq!(report(&rig)["wanted"], json!([]));
    release.notify_waiters();
    first.abort();
    second.abort();
}

#[tokio::test]
async fn gw7a2_a_running_engine_that_is_down_or_lacks_the_name_is_503_and_starts_nothing() {
    let other = Upstream::start(&["other"], json_answer("{}")).await;
    for address in [refused_address().await, other.addr] {
        let rows = vec![
            row(A, address, "running", true, ALPHA),
            stopped(B, ALPHA).await,
        ];
        let rig = node(rows, limits(|_| {})).await;
        rig.gateway.probe_round().await;
        let got = done(ask(&rig, CHAT, "alpha")).await;
        assert_eq!(got.0, 503, "{}", got.2);
        assert!(got.2.contains("model_unavailable"), "{}", got.2);
        assert_eq!(report(&rig)["wanted"], json!([]));
    }
}

#[tokio::test]
async fn gw7a2_an_unmarked_stopped_model_is_404_and_not_listed() {
    let rows = vec![
        row(A, refused_address().await, "stopped", false, ALPHA),
        row(B, refused_address().await, "failed", false, BETA),
    ];
    let rig = node(rows, limits(|_| {})).await;
    for model in ["alpha", "beta"] {
        let got = done(ask(&rig, CHAT, model)).await;
        assert_eq!(got.0, 404, "{}", got.2);
        assert!(got.2.contains("model_not_found"), "{}", got.2);
    }
    assert!(listed(&rig).await.is_empty());
    assert_eq!(report(&rig)["wanted"], json!([]));
}

#[tokio::test]
async fn gw7a2_no_manager_for_15_seconds_is_503_for_the_held() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|_| {})).await;
    let t0 = Instant::now();
    rig.gateway.apply_sync(Ok(answer(&[], &[])), t0);
    let mut waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    for secs in [1, 14] {
        let at = t0 + Duration::from_secs(secs);
        rig.gateway.apply_sync(Err(ClientError::Unavailable), at);
    }
    let early = tokio::time::timeout(Duration::from_millis(50), &mut waiter).await;
    assert!(early.is_err(), "14 s is still held: {early:?}");
    rig.gateway
        .apply_sync(Err(ClientError::Unavailable), t0 + Duration::from_secs(15));
    assert_refused(done(waiter).await, 503, "model_unavailable", "30");
    assert_eq!(report(&rig)["wanted"], json!([]));
}

/// A manager the driver calls: its configuration and answer are the test's.
struct Manager {
    config: Mutex<GatewayConfig>,
    answer: Mutex<String>,
    pulls: AtomicUsize,
    syncs: Mutex<Vec<Value>>,
}

impl Source for Manager {
    fn gateway_config(&self) -> Result<GatewayConfig, ClientError> {
        self.pulls.fetch_add(1, Ordering::SeqCst);
        Ok(self.config.lock().unwrap().clone())
    }

    fn engine_sync(&self, report: &str) -> Result<String, ClientError> {
        let report = serde_json::from_str(report).unwrap_or(Value::Null);
        self.syncs.lock().unwrap().push(report);
        Ok(self.answer.lock().unwrap().clone())
    }
}

impl Manager {
    fn wants(&self) -> usize {
        self.syncs
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r["wanted"][0]["profile"] == json!("p1"))
            .count()
    }
}

/// A rig over one stopped engine, driven with a pull and a probe a minute apart,
/// after the first pull and sync.
async fn driven() -> (Rig, Arc<Manager>, oneshot::Sender<()>) {
    let rows = vec![stopped(B, ALPHA).await];
    let rig = node(rows.clone(), limits(|_| {})).await;
    let manager = Arc::new(Manager {
        config: Mutex::new(config(&[&rig.key], rows)),
        answer: Mutex::new(answer(&[], &[])),
        pulls: AtomicUsize::new(0),
        syncs: Mutex::default(),
    });
    let (stop, stopped) = oneshot::channel::<()>();
    let cadence = Cadence {
        pull: Duration::from_secs(60),
        pull_bound: Duration::from_secs(5),
        probe: Duration::from_secs(60),
        stop_grace: Duration::from_secs(1),
    };
    tokio::spawn(drive(
        rig.gateway.clone(),
        manager.clone(),
        cadence,
        async move {
            let _ = stopped.await;
        },
    ));
    until("the first pull and sync", || {
        manager.pulls.load(Ordering::SeqCst) >= 1 && !manager.syncs.lock().unwrap().is_empty()
    })
    .await;
    (rig, manager, stop)
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a2_a_new_want_is_synced_at_once_and_then_each_second() {
    let (rig, manager, _stop) = driven().await;
    let asked = Instant::now();
    let waiter = ask(&rig, CHAT, "alpha");
    until("a sync with the want", || manager.wants() >= 1).await;
    let gap = asked.elapsed();
    assert!(gap < Duration::from_millis(800), "not at once: {gap:?}");
    until("another while it is wanted", || manager.wants() >= 2).await;
    waiter.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a2_ready_with_an_old_row_pulls_and_probes_at_once() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let (rig, manager, _stop) = driven().await;
    let waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    *manager.config.lock().unwrap() =
        config(&[&rig.key], vec![row(B, up.addr, "running", true, ALPHA)]);
    *manager.answer.lock().unwrap() = answer(&[], &[("p1", "ready", None, 0)]);
    let got = done(waiter).await;
    assert_eq!(got.0, 200, "{}", got.2);
}

/// Waits (bounded by `bound`) until the last report the manager got wants nothing.
async fn reported_unwanted(manager: &Manager, bound: Duration) -> bool {
    tokio::time::timeout(bound, async {
        while manager
            .syncs
            .lock()
            .unwrap()
            .last()
            .map(|r| r["wanted"].clone())
            != Some(json!([]))
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .is_ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a2_the_end_of_the_last_want_is_synced_at_once() {
    for refused in [true, false] {
        let (rig, manager, _stop) = driven().await;
        let waiter = ask(&rig, CHAT, "alpha");
        // Right after a sync: the next of the 1 s pace is a whole second away.
        until("a sync with the want", || manager.wants() >= 1).await;
        let seen = manager.wants();
        until("a paced sync", || manager.wants() > seen).await;
        if refused {
            *manager.answer.lock().unwrap() =
                answer(&[], &[("p1", "refused", Some("engine-failed"), 41)]);
            assert_refused(done(waiter).await, 503, "engine_failed", "41");
        } else {
            waiter.abort();
            held(&rig, 0).await;
        }
        assert!(
            reported_unwanted(&manager, Duration::from_millis(500)).await,
            "refused {refused}: the want's end waited for the pace"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn gw7a2_a_client_retrying_a_refused_want_makes_a_bounded_number_of_syncs() {
    let (rig, manager, _stop) = driven().await;
    *manager.answer.lock().unwrap() = answer(&[], &[("p1", "refused", Some("engine-failed"), 41)]);
    let before = manager.syncs.lock().unwrap().len();
    let since = Instant::now();
    let mut retries = 0;
    while since.elapsed() < Duration::from_secs(1) {
        assert_refused(
            done(ask(&rig, CHAT, "alpha")).await,
            503,
            "engine_failed",
            "41",
        );
        retries += 1;
    }
    let syncs = manager.syncs.lock().unwrap().len() - before;
    // At most one each 100 ms, however often the client asks, and two of margin.
    let most = since.elapsed().as_millis() as usize / 100 + 2;
    assert!(retries >= 2, "the client did not retry: {retries}");
    assert!(
        syncs <= most,
        "{syncs} syncs for {retries} retries, at most {most}"
    );
}

// SW3: the figures the manager gives in the answer's `hold` member.

/// An answer closing `closed`, with `hold` as its member of that name.
fn holding(closed: &[&str], hold: Value) -> String {
    json!({"epoch": 1, "closed": closed, "verdicts": [], "hold": hold}).to_string()
}

#[tokio::test]
async fn sw3_a_shorter_wait_ends_a_request_already_held() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|_| {})).await;
    let arrived = Instant::now();
    let (addr, auth) = (rig.addr, rig.bearer());
    let waiter = tokio::spawn(async move {
        let body = json!({"model": "alpha", "messages": []}).to_string();
        let bound = Duration::from_secs(13);
        let headers = [("authorization", auth.as_str())];
        let live = send_within(bound, addr, "POST", CHAT, &headers, body.into_bytes()).await?;
        let status = live.status;
        let retry = live
            .headers
            .get("retry-after")
            .map(|v| v.to_str().unwrap().to_string());
        let text = String::from_utf8_lossy(&live.all().await).into_owned();
        Ok::<_, String>((status, retry, text))
    });
    held(&rig, 1).await;
    // The least the wait may be, and less than the manager's silence.
    sync(&rig, holding(&[], json!({"wait": 10})));
    let got = waiter
        .await
        .expect("the request")
        .expect("still held past the answer's wait");
    assert_refused(got, 503, "engine_busy", "30");
    assert!(
        arrived.elapsed() >= Duration::from_secs(10),
        "from the arrival: {:?}",
        arrived.elapsed()
    );
}

#[tokio::test]
async fn sw3_a_longer_wait_keeps_a_request_already_held() {
    let rig = node(
        vec![stopped(B, ALPHA).await],
        limits(|l| l.hold = Duration::from_millis(500)),
    )
    .await;
    let mut waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    sync(&rig, holding(&[], json!({"wait": 3600})));
    let early = tokio::time::timeout(Duration::from_millis(900), &mut waiter).await;
    assert!(early.is_err(), "ended at the gateway's own wait: {early:?}");
    assert_eq!(rig.gateway.held(), 1);
    waiter.abort();
}

#[tokio::test]
async fn sw3_a_lower_held_refuses_the_next_and_keeps_the_present_ones() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|_| {})).await;
    let present: Vec<Answered> = (0..3).map(|_| ask(&rig, CHAT, "alpha")).collect();
    held(&rig, 3).await;
    sync(&rig, holding(&[], json!({"held": 2, "retry_after": 41})));
    let over = done(ask(&rig, CHAT, "alpha")).await;
    assert_refused(over, 429, "too_many_waiting", "41");
    assert_eq!(rig.gateway.held(), 3);
    assert!(
        present.iter().all(|w| !w.is_finished()),
        "one was turned away"
    );

    present[0].abort();
    present[1].abort();
    held(&rig, 1).await;
    let next = ask(&rig, CHAT, "alpha");
    held(&rig, 2).await;
    // The figures last given hold while the manager does not answer.
    rig.gateway
        .apply_sync(Err(ClientError::Unavailable), Instant::now());
    let over = done(ask(&rig, CHAT, "alpha")).await;
    assert_refused(over, 429, "too_many_waiting", "41");
    present[2].abort();
    next.abort();
}

#[tokio::test]
async fn sw3_a_higher_held_admits_more_than_the_gateways_own() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|l| l.held = 1)).await;
    sync(&rig, holding(&[], json!({"held": 3})));
    let waiters: Vec<Answered> = (0..3).map(|_| ask(&rig, CHAT, "alpha")).collect();
    held(&rig, 3).await;
    let over = done(ask(&rig, CHAT, "alpha")).await;
    assert_refused(over, 429, "too_many_waiting", "30");
    waiters.iter().for_each(JoinHandle::abort);
}

#[tokio::test]
async fn sw3_the_answers_retry_after_is_on_engine_busy() {
    let rig = node(
        vec![stopped(B, ALPHA).await],
        limits(|l| l.hold = Duration::from_millis(100)),
    )
    .await;
    sync(&rig, holding(&[], json!({"retry_after": 41})));
    let got = done(ask(&rig, CHAT, "alpha")).await;
    assert_refused(got, 503, "engine_busy", "41");
}

#[tokio::test]
async fn sw3_the_closes_grace_is_the_answers_for_a_request_already_held() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let embed = Upstream::start(&["embed"], json_answer("{}")).await;
    let rows = vec![
        row(A, up.addr, "running", true, ALPHA),
        row(C, embed.addr, "running", false, EMBED),
    ];
    let rig = node(
        rows,
        limits(|l| {
            l.in_flight = 1;
            l.queue_length = 0;
            l.close_grace = Duration::from_millis(500);
        }),
    )
    .await;
    rig.gateway.probe_round().await;
    sync(&rig, answer(&[A], &[]));
    let waiter = ask(&rig, CHAT, "alpha");
    held(&rig, 1).await;
    let since = Instant::now();
    sync(&rig, holding(&[A], json!({"close": 60})));
    // Past the gateway's own grace.
    tokio::time::sleep_until((since + Duration::from_millis(900)).into()).await;
    let got = done(ask(&rig, EMBEDDINGS, "embed")).await;
    assert_refused(got, 429, "too_many_requests", "1");
    waiter.abort();
}

#[tokio::test]
async fn sw3_an_answer_with_no_hold_or_members_out_of_range_changes_nothing() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let embed = Upstream::start(&["embed"], json_answer("{}")).await;
    for hold in [
        None,
        Some(json!({"close": 4, "wait": 9, "held": 0, "retry_after": 0})),
        Some(json!({"close": 61, "wait": 3601, "held": 257, "retry_after": 3601})),
        Some(json!({"close": "60", "wait": -1, "held": 2.5, "retry_after": null})),
        Some(json!("60")),
    ] {
        let what = format!("{hold:?}");
        let rows = vec![
            row(A, up.addr, "running", true, ALPHA),
            row(C, embed.addr, "running", false, EMBED),
        ];
        let rig = node(
            rows,
            limits(|l| {
                l.in_flight = 1;
                l.queue_length = 0;
                l.held = 1;
                l.hold = Duration::from_secs(1);
                l.close_grace = Duration::from_millis(50);
            }),
        )
        .await;
        rig.gateway.probe_round().await;
        match hold {
            None => sync(&rig, answer(&[A], &[])),
            Some(hold) => sync(&rig, holding(&[A], hold)),
        }
        assert_eq!(
            report(&rig)["epoch"],
            json!(1),
            "{what}: the answer is taken"
        );
        let first = ask(&rig, CHAT, "alpha");
        held(&rig, 1).await;
        // Its own grace passes and the place is free again.
        let freed = tokio::time::timeout(Duration::from_millis(600), async {
            while done(ask(&rig, EMBEDDINGS, "embed")).await.0 != 200 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        assert!(freed.is_ok(), "{what}: the place was never given back");
        let over = done(ask(&rig, CHAT, "alpha")).await;
        assert_refused(over, 429, "too_many_waiting", "30");
        assert_refused(done(first).await, 503, "engine_busy", "30");
    }
}

#[tokio::test]
async fn sw3_a_member_out_of_range_leaves_the_others_obeyed() {
    let rig = node(vec![stopped(B, ALPHA).await], limits(|l| l.held = 1)).await;
    let hold = json!({"close": 4, "wait": 9, "held": 2, "retry_after": 41});
    sync(&rig, holding(&[], hold));
    let waiters: Vec<Answered> = (0..2).map(|_| ask(&rig, CHAT, "alpha")).collect();
    held(&rig, 2).await;
    let over = done(ask(&rig, CHAT, "alpha")).await;
    assert_refused(over, 429, "too_many_waiting", "41");
    waiters.iter().for_each(JoinHandle::abort);
}
