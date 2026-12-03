//! GW4a: least in flight, the same name on two profiles, and failover once before
//! any byte reached the client (ARCHITECTURE.md, "Balancing", "Failover").

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use common::Memory;
use pai_gateway::Limits;
use tokio::sync::Notify;

/// Waits (bounded) for a request line that `pick` accepts.
async fn wait_line(log: &Memory, pick: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
    tokio::time::timeout(WAIT, async {
        loop {
            let found = log
                .lines()
                .iter()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .filter(|v| v["event"] == "request")
                .find(|v| pick(v));
            if let Some(line) = found {
                return line;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("no request line matched within the bound")
}

const ALPHA: &str = r#"{"model":"alpha","messages":[]}"#;

fn limits(f: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = Limits::DESIGN;
    f(&mut limits);
    limits
}

async fn answering(name: &str) -> Upstream {
    let _ = name;
    Upstream::start(&["alpha"], json_answer("{}")).await
}

#[tokio::test]
async fn gw4_least_in_flight_sends_a_second_request_to_the_idle_instance() {
    let release = Arc::new(Notify::new());
    let busy = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let idle = answering("idle").await;
    let rig = rig(
        &[
            ("a", &busy, &[("alpha", "p1")][..]),
            ("b", &idle, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let auth = rig.bearer();
    let first = tokio::spawn({
        let (addr, auth) = (rig.addr, auth.clone());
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
    busy.wait_hits(1).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        idle.hits(),
        1,
        "the second request took the instance with nothing in flight"
    );
    release.notify_one();
    assert_eq!(first.await.unwrap().unwrap().status, 200);
}

#[tokio::test]
async fn gw4_idle_instances_share_by_the_one_served_longest_ago() {
    let a = answering("a").await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let auth = rig.bearer();
    for _ in 0..2 {
        let (status, _, _) = post(
            rig.addr,
            "/v1/chat/completions",
            &[("authorization", &auth)],
            ALPHA,
        )
        .await;
        assert_eq!(status, 200);
    }
    assert_eq!(
        (a.hits(), b.hits()),
        (1, 1),
        "two idle instances each served once"
    );
}

#[tokio::test]
async fn gw4_one_name_on_two_profiles_is_never_balanced() {
    let a = answering("a").await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p2")][..]),
        ],
        None,
    )
    .await;
    let auth = rig.bearer();
    for _ in 0..4 {
        let _ = post(
            rig.addr,
            "/v1/chat/completions",
            &[("authorization", &auth)],
            ALPHA,
        )
        .await;
    }
    // Assumption: the name is served by one profile's group, so exactly one of the
    // two instances takes every request. The design does not name this case.
    assert!(
        (a.hits() == 0) != (b.hits() == 0),
        "a={} b={}: the name was balanced across two profiles, or not served",
        a.hits(),
        b.hits()
    );
}

#[tokio::test]
async fn gw4_a_refused_connect_is_retried_once_on_another_instance() {
    let a = answering("a").await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    a.stop();
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(b.hits(), 1, "the retry reached the other instance");
}

#[tokio::test]
async fn gw4_a_connection_lost_before_headers_is_retried_once_on_another_instance() {
    let a = Upstream::start(&["alpha"], Script::Lost).await;
    let b = answering("b").await;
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
    assert_eq!((a.hits(), b.hits()), (1, 1));
}

#[tokio::test]
async fn gw4_a_503_is_retried_once_on_another_instance() {
    let a = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 503,
            headers: vec![],
            body: b"{}".to_vec(),
        },
    )
    .await;
    let b = answering("b").await;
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
    assert_eq!(b.hits(), 1);
}

#[tokio::test]
async fn gw4_a_500_is_not_retried() {
    let a = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 500,
            headers: vec![],
            body: b"{}".to_vec(),
        },
    )
    .await;
    let b = answering("b").await;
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
    assert_eq!(status, 500);
    assert_eq!(b.hits(), 0);
}

#[tokio::test]
async fn gw4_a_429_is_not_retried() {
    let a = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 429,
            headers: vec![("Retry-After".into(), "2".into())],
            body: b"{}".to_vec(),
        },
    )
    .await;
    let b = answering("b").await;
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
    assert_eq!(status, 429);
    assert_eq!(b.hits(), 0);
}

#[tokio::test]
async fn gw4_no_retry_once_the_head_has_reached_the_client() {
    // The stream's first bytes go out with its head; it then ends, so the
    // failure is after the head and the other instance is never asked.
    let release = Arc::new(Notify::new());
    release.notify_one();
    let a = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {}\n\n".to_vec(),
            rest: Vec::new(),
            release,
        },
    )
    .await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    assert_eq!(live.status, 200);
    let _ = live.all().await;
    assert_eq!(b.hits(), 0, "nothing is retried after the head");
}

#[tokio::test]
async fn gw4_a_timeout_before_headers_is_504_and_not_retried() {
    let a = Upstream::start(&["alpha"], Script::Hang).await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        Some(limits(|l| l.first_byte = Duration::from_millis(300))),
    )
    .await;
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 504);
    assert!(body.contains("upstream_timeout"), "{body}");
    assert_eq!(b.hits(), 0, "a timeout is not retried");
}

#[tokio::test]
async fn gw4_no_backend_left_to_try_is_502_upstream_failed() {
    // Assumption: the failed attempt is counted (the backend is down at once), and
    // with no other backend the answer is 502, which the design gives for "nothing sent yet".
    let a = answering("a").await;
    let rig = rig(&[("a", &a, &[("alpha", "p1")][..])], None).await;
    a.stop();
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 502);
    assert!(body.contains("upstream_failed"), "{body}");
}

#[tokio::test]
async fn gw4_a_finished_request_frees_its_backend_for_the_next_choice() {
    // A is served first and held; B is served second and finishes; then A finishes.
    // Its count is back to zero, so A (served longest ago) takes the next request.
    let release = Arc::new(Notify::new());
    let a = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let auth = rig.bearer();
    let first = tokio::spawn({
        let (addr, auth) = (rig.addr, auth.clone());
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
    a.wait_hits(1).await;
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(b.hits(), 1);
    release.notify_one();
    // Read the first answer to its end: its backend slot is released when its body ends.
    let first = first.await.unwrap().expect("the held request failed");
    assert_eq!(first.status, 200);
    let _ = first.all().await;
    a.set(json_answer("{}"));
    let third = match send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA.into(),
    )
    .await
    {
        Ok(live) => live,
        Err(e) => {
            for line in rig.log.lines() {
                eprintln!("gateway log: {line}");
            }
            panic!("the third request failed: {e}");
        }
    };
    assert_eq!(third.status, 200);
    let _ = third.all().await;
    assert_eq!(
        a.hits(),
        2,
        "the finished request still counted as in flight at A"
    );
}

#[tokio::test]
async fn gw4_the_choice_counts_the_requests_in_flight_now_not_those_served() {
    // R1 finishes at A. R2 is held at B. R3 and R4 finish at A: A is served twice and
    // has nothing in flight, B has one in flight. R4 goes to A.
    let release = Arc::new(Notify::new());
    let a = answering("a").await;
    let b = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let auth = rig.bearer();
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200);
    let held = tokio::spawn({
        let (addr, auth) = (rig.addr, auth.clone());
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
    b.wait_hits(1).await;
    for round in 0..2 {
        let (status, _, _) = post(
            rig.addr,
            "/v1/chat/completions",
            &[("authorization", &auth)],
            ALPHA,
        )
        .await;
        assert_eq!(status, 200, "round {round}");
    }
    assert_eq!(
        (a.hits(), b.hits()),
        (3, 1),
        "a request was sent to the instance with one in flight"
    );
    release.notify_one();
    let _ = held.await;
}

/// The client leaves A's held request: mid-stream (A streams its first chunk, the
/// client drops after it) or before headers (A holds its answer, the client aborts).
/// Waits (bounded) until A sees the gateway close its socket.
async fn leave_held(a: &Upstream, rig: &Rig, mid_stream: bool) {
    let auth = rig.bearer();
    if mid_stream {
        let mut live = send(
            rig.addr,
            "POST",
            "/v1/chat/completions",
            &[("authorization", &auth)],
            ALPHA.into(),
        )
        .await
        .unwrap();
        let _ = tokio::time::timeout(WAIT, live.next_chunk()).await;
        drop(live);
    } else {
        let before = a.hits();
        let client = tokio::spawn({
            let (addr, auth) = (rig.addr, auth.clone());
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
        a.wait_hits(before + 1).await;
        client.abort();
    }
    tokio::time::timeout(WAIT, a.gone.notified())
        .await
        .expect("A's socket stayed open after the client left");
}

/// Order: a quick request to A, a quick request to B; then A holds a request the
/// client leaves; B is served; A must then be chosen (the least recently served, with
/// nothing in flight). A slot that leaked would count A busy and send the request to B.
async fn left_backend_is_chosen_again(
    a: &Upstream,
    b: &Upstream,
    rig: &Rig,
    held: Script,
    mid_stream: bool,
) {
    let auth = rig.bearer();
    let (s, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(s, 200);
    let (s, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(
        (a.hits(), b.hits()),
        (1, 1),
        "the first two requests went to A then B"
    );
    a.set(held);
    leave_held(a, rig, mid_stream).await;
    let (s, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(
        b.hits(),
        2,
        "the request after the left one did not go to B"
    );
    a.set(json_answer("{}"));
    let (s, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(s, 200);
    assert_eq!(a.hits(), 3, "A's slot was not freed when the client left");
}

#[tokio::test]
async fn gw4_a_client_gone_mid_stream_frees_its_backend_slot() {
    let a = Upstream::start(&["alpha"], json_answer("{}")).await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    let held = Script::Stream {
        first: b"data: {}\n\n".to_vec(),
        rest: Vec::new(),
        release: Arc::new(Notify::new()),
    };
    left_backend_is_chosen_again(&a, &b, &rig, held, true).await;
}

#[tokio::test]
async fn gw4_a_client_gone_before_headers_frees_its_backend_slot() {
    let a = Upstream::start(&["alpha"], json_answer("{}")).await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    left_backend_is_chosen_again(&a, &b, &rig, Script::Hang, false).await;
}

#[tokio::test]
async fn gw4_the_first_backend_refusing_and_the_second_hanging_is_504_upstream_timeout() {
    let a = Upstream::start(&["alpha"], json_answer("{}")).await;
    let b = Upstream::start(&["alpha"], Script::Hang).await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        Some(limits(|l| l.first_byte = Duration::from_millis(300))),
    )
    .await;
    a.stop();
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 504, "{body}");
    assert!(body.contains("upstream_timeout"), "{body}");
}

#[tokio::test]
async fn gw4_a_held_503_relayed_after_a_failed_retry_is_retried_with_the_first_backend_name() {
    let a = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 503,
            headers: vec![],
            body: b"A503".to_vec(),
        },
    )
    .await;
    let b = answering("b").await;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    b.stop();
    let (status, _, body) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA,
    )
    .await;
    assert_eq!(status, 503);
    assert_eq!(body, "A503");
    let line = wait_line(&rig.log, |v| v["route"] == "/v1/chat/completions").await;
    assert_eq!(line["retried"], true, "{line}");
    assert_eq!(line["backend"], "a", "{line}");
}
