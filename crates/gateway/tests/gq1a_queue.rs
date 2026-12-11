//! GQ1a (ARCHITECTURE.md, "Waiting for a place"): over `in_flight` places a request
//! waits in a FIFO queue of `queue_length` tickets, up to `queue_wait`; the end of
//! the wait is 429 `queue_timeout`, a full queue is 429 `too_many_requests`.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use common::Memory;
use pai_gateway::{Gateway, Limits};
use serde_json::Value;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

const PATH: &str = "/v1/chat/completions";

fn limits(f: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::DESIGN;
    f(&mut limits);
    limits
}

/// A chat body the upstream can tell apart by its `tag`.
fn body(tag: &str) -> Vec<u8> {
    format!(r#"{{"model":"alpha","messages":[],"tag":"{tag}"}}"#).into_bytes()
}

/// An upstream whose relayed requests wait for `release` (the first one only:
/// `open` swaps the script before it fires).
async fn held_upstream(release: Arc<Notify>) -> Upstream {
    Upstream::start(
        &["alpha"],
        Script::Gated {
            release,
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await
}

/// Lets the held request go, and answers every later one at once.
fn open(up: &Upstream, release: &Notify) {
    up.set(json_answer("{}"));
    release.notify_one();
}

/// A request sent from its own task, so the test can go on while it waits.
fn post_later(rig: &Rig, tag: &str) -> JoinHandle<Result<Live, String>> {
    let (addr, auth) = (rig.addr, rig.bearer());
    let text = body(tag);
    tokio::spawn(async move { send(addr, "POST", PATH, &[("authorization", &auth)], text).await })
}

/// Waits (bounded) until `ok` holds.
async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let done = tokio::time::timeout(WAIT, async {
        while !ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(done.is_ok(), "{what} within the bound");
}

/// Waits (bounded) until exactly `n` requests wait for a place.
async fn queued_is(gateway: &Gateway, n: usize) {
    until(&format!("{n} request(s) waiting for a place"), || {
        gateway.queued() == n
    })
    .await;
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

/// The request lines of the log, the first one with `pick` true (bounded).
async fn line_where(log: &Memory, pick: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(WAIT, async {
        loop {
            let found = log
                .lines()
                .iter()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .find(|v| v["event"] == "request" && pick(v));
            if let Some(line) = found {
                return line;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no request line matched within the bound")
}

/// The position of the relayed request tagged `tag` among the upstream's requests.
fn position_of(up: &Upstream, tag: &str) -> Option<usize> {
    let needle = format!("\"tag\":\"{tag}\"");
    up.seen()
        .iter()
        .position(|seen| String::from_utf8_lossy(&seen.body).contains(&needle))
}

#[tokio::test]
async fn gq1a_1_a_waiter_is_relayed_when_the_place_frees_and_its_line_has_queued_ms() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 1;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let waiter = post_later(&rig, "waiter");
    queued_is(&rig.gateway, 1).await;
    open(&up, &release);
    let first = first.await.unwrap().unwrap();
    assert_eq!(first.status, 200);
    let _ = first.all().await;
    let waiter = waiter.await.unwrap().expect("the waiter failed");
    assert_eq!(
        waiter.status, 200,
        "a waiter is relayed once its place frees"
    );
    let _ = waiter.all().await;
    let line = line_where(&rig.log, |v| v.get("queued_ms").is_some()).await;
    assert_eq!(line["status"], 200);
    assert!(line["queued_ms"].is_number(), "{line}");
}

#[tokio::test]
async fn gq1a_2_a_request_past_a_full_queue_is_429_at_once_and_never_relayed() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 1;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let waiter = post_later(&rig, "waiter");
    queued_is(&rig.gateway, 1).await;
    let third = tokio::time::timeout(
        Duration::from_secs(2),
        send(
            rig.addr,
            "POST",
            PATH,
            &[("authorization", &rig.bearer())],
            body("third"),
        ),
    )
    .await
    .expect("a full queue did not answer at once")
    .unwrap();
    assert_eq!(third.status, 429);
    assert_eq!(third.headers.get("retry-after").unwrap(), "1");
    assert_eq!(
        code_of(&String::from_utf8_lossy(&third.all().await)),
        "too_many_requests"
    );
    assert_eq!(
        up.hits(),
        1,
        "the refused request never reached the upstream"
    );
    open(&up, &release);
    let _ = first.await;
    let _ = waiter.await;
}

#[tokio::test]
async fn gq1a_3_a_waiter_whose_wait_ends_is_429_queue_timeout_and_never_relayed() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 1;
            l.queue_wait = Duration::from_millis(300);
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let waiter = send(
        rig.addr,
        "POST",
        PATH,
        &[("authorization", &rig.bearer())],
        body("waiter"),
    )
    .await
    .unwrap();
    assert_eq!(waiter.status, 429);
    assert_eq!(waiter.headers.get("retry-after").unwrap(), "1");
    assert_eq!(
        code_of(&String::from_utf8_lossy(&waiter.all().await)),
        "queue_timeout"
    );
    let line = line_where(&rig.log, |v| v["outcome"] == "wait-timeout").await;
    assert_eq!(line["status"], 429);
    assert_eq!(
        up.hits(),
        1,
        "the timed-out waiter never reached the upstream"
    );
    open(&up, &release);
    let _ = first.await;
}

#[tokio::test]
async fn gq1a_4_two_waiters_are_relayed_in_the_order_they_queued() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 2;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let a = post_later(&rig, "A");
    queued_is(&rig.gateway, 1).await;
    let b = post_later(&rig, "B");
    queued_is(&rig.gateway, 2).await;
    open(&up, &release);
    for answer in [first, a, b] {
        let live = answer.await.unwrap().expect("a request failed");
        assert_eq!(live.status, 200);
        let _ = live.all().await;
    }
    let (pa, pb) = (position_of(&up, "A"), position_of(&up, "B"));
    assert!(pa.is_some() && pb.is_some(), "both waiters were relayed");
    assert!(pa < pb, "A queued first, so A is relayed first");
}

#[tokio::test]
async fn gq1a_5_a_waiter_whose_client_leaves_never_reaches_the_upstream_and_the_next_is_relayed() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 2;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let leaver = post_later(&rig, "A");
    queued_is(&rig.gateway, 1).await;
    let next = post_later(&rig, "B");
    queued_is(&rig.gateway, 2).await;
    leaver.abort();
    queued_is(&rig.gateway, 1).await;
    open(&up, &release);
    let next = next.await.unwrap().expect("the next waiter failed");
    assert_eq!(next.status, 200);
    let _ = next.all().await;
    let _ = first.await;
    assert_eq!(position_of(&up, "A"), None, "the leaver was never relayed");
    assert!(
        position_of(&up, "B").is_some(),
        "the waiter behind it was relayed"
    );
}

#[tokio::test]
async fn gq1a_6_a_leaver_frees_its_ticket_so_a_new_request_queues_instead_of_429() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 1;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let leaver = post_later(&rig, "A");
    queued_is(&rig.gateway, 1).await;
    leaver.abort();
    queued_is(&rig.gateway, 0).await;
    let next = post_later(&rig, "B");
    queued_is(&rig.gateway, 1).await;
    open(&up, &release);
    let next = next.await.unwrap().expect("the new request failed");
    assert_eq!(
        next.status, 200,
        "the freed ticket let the new request queue"
    );
    let _ = next.all().await;
    let _ = first.await;
}

#[tokio::test]
async fn gq1a_7_an_oversized_body_that_waited_is_413_only_after_its_place() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 1;
            l.body_bytes = 1024;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let (addr, auth) = (rig.addr, rig.bearer());
    let big = format!(r#"{{"model":"alpha","pad":"{}"}}"#, "x".repeat(2048)).into_bytes();
    let waiter =
        tokio::spawn(
            async move { send(addr, "POST", PATH, &[("authorization", &auth)], big).await },
        );
    queued_is(&rig.gateway, 1).await;
    assert!(
        !waiter.is_finished(),
        "the oversized waiter was answered before its place"
    );
    open(&up, &release);
    let waiter = waiter.await.unwrap().expect("the waiter failed");
    assert_eq!(waiter.status, 413);
    assert_eq!(
        code_of(&String::from_utf8_lossy(&waiter.all().await)),
        "request_too_large"
    );
    assert_eq!(
        up.hits(),
        1,
        "the oversized request never reached the upstream"
    );
    let _ = first.await;
}

#[tokio::test]
async fn gq1a_8_get_v1_models_answers_while_every_place_and_the_queue_are_full() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 1;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let waiter = post_later(&rig, "waiter");
    queued_is(&rig.gateway, 1).await;
    let models = tokio::time::timeout(
        Duration::from_secs(2),
        send(
            rig.addr,
            "GET",
            "/v1/models",
            &[("authorization", &rig.bearer())],
            Vec::new(),
        ),
    )
    .await
    .expect("GET /v1/models queued behind the places")
    .unwrap();
    assert_eq!(models.status, 200);
    assert!(String::from_utf8_lossy(&models.all().await).contains("alpha"));
    open(&up, &release);
    let _ = first.await;
    let _ = waiter.await;
}

#[tokio::test]
async fn gq1a_9_a_request_with_a_bad_key_is_401_and_takes_no_ticket() {
    let release = Arc::new(Notify::new());
    let up = held_upstream(release.clone()).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 1;
        })),
    )
    .await;
    let first = post_later(&rig, "first");
    up.wait_hits(1).await;
    let waiter = post_later(&rig, "waiter");
    queued_is(&rig.gateway, 1).await;
    let refused = send(
        rig.addr,
        "POST",
        PATH,
        &[("authorization", "Bearer not-a-key")],
        body("bad"),
    )
    .await
    .unwrap();
    assert_eq!(refused.status, 401);
    assert_eq!(
        code_of(&String::from_utf8_lossy(&refused.all().await)),
        "invalid_api_key"
    );
    queued_is(&rig.gateway, 1).await;
    open(&up, &release);
    let _ = first.await;
    let _ = waiter.await;
}

#[tokio::test]
async fn gq1a_10_a_request_that_did_not_wait_has_no_queued_ms() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        PATH,
        &[("authorization", &rig.bearer())],
        body("solo"),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 200);
    let _ = live.all().await;
    let line = line_where(&rig.log, |v| v["outcome"] == "done").await;
    assert!(line.get("queued_ms").is_none(), "{line}");
}

#[tokio::test]
async fn gq1a_11_the_design_queue_is_256_tickets_for_30_s() {
    let design = Limits::DESIGN;
    assert_eq!(design.queue_length, 256);
    assert_eq!(design.queue_wait, Duration::from_secs(30));
}

#[tokio::test]
async fn gq1a_12_the_design_connections_are_places_plus_queue_plus_32() {
    assert_eq!(Limits::DESIGN.connections, 320);
}

/// GQ1b: the first-byte clock of the relay starts when the request has its place,
/// not at the request's start: a waiter that queued longer than `first_byte` still
/// gets its prompt answer. The two places are held by backend streams that the
/// gateway ends at `first_byte` of silence, so the waiter's wait is about twice it.
#[tokio::test]
async fn gq1b_a_waiter_that_queued_longer_than_first_byte_still_gets_its_answer() {
    const FIRST_BYTE: Duration = Duration::from_millis(500);
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"{".to_vec(),
            rest: b"}".to_vec(),
            release: Arc::new(Notify::new()),
        },
    )
    .await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(limits(|l| {
            l.in_flight = 1;
            l.queue_length = 2;
            l.queue_wait = Duration::from_secs(10);
            l.first_byte = FIRST_BYTE;
        })),
    )
    .await;
    let holder = post_later(&rig, "holder");
    up.wait_hits(1).await;
    let second = post_later(&rig, "second");
    queued_is(&rig.gateway, 1).await;
    let waiter = post_later(&rig, "waiter");
    queued_is(&rig.gateway, 2).await;
    // The second request takes the place the holder's silence frees; the waiter
    // after it is answered at once.
    up.wait_hits(2).await;
    up.set(json_answer("{\"ok\":true}"));
    let waiter = waiter.await.unwrap().expect("the waiter failed");
    assert_eq!(
        waiter.status, 200,
        "a waiter that queued longer than first_byte is answered, not timed out"
    );
    assert_eq!(waiter.all().await, b"{\"ok\":true}".to_vec());
    holder.abort();
    second.abort();
    let line = line_where(&rig.log, |v| {
        v["outcome"] == "done"
            && v["queued_ms"].as_u64() > Some(FIRST_BYTE.as_millis() as u64 * 3 / 2)
    })
    .await;
    assert!(
        line["first_byte_ms"].as_u64() > Some(FIRST_BYTE.as_millis() as u64 * 3 / 2),
        "first_byte_ms counts from the request's start, the wait included: {line}"
    );
}
