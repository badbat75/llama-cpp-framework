//! GW5: conversation affinity through the router (ARCHITECTURE.md, "The gateway",
//! "The conversation's key"). Growing turns stay on one backend; the sticky one
//! that is down is replaced and the new choice sticks.

mod common;

use common::relay::*;

fn turns(first: &str, n: usize) -> String {
    let mut m = vec![format!(r#"{{"role":"user","content":"{first}"}}"#)];
    for i in 1..n {
        m.push(format!(r#"{{"role":"assistant","content":"a{i}"}}"#));
        m.push(format!(r#"{{"role":"user","content":"u{i}"}}"#));
    }
    format!(r#"{{"model":"alpha","messages":[{}]}}"#, m.join(","))
}

async fn up() -> Upstream {
    Upstream::start(&["alpha"], json_answer("{}")).await
}

async fn ask(rig: &Rig, body: String) -> u16 {
    let auth = rig.bearer();
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        &body,
    )
    .await;
    status
}

#[tokio::test]
async fn gw5_growing_turns_stay_on_one_backend_while_the_other_is_idle() {
    let (a, b) = (up().await, up().await);
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    for n in 1..=3 {
        assert_eq!(ask(&rig, turns("hello", n)).await, 200);
    }
    let hits = (a.hits(), b.hits());
    assert!(
        hits == (3, 0) || hits == (0, 3),
        "three turns of one conversation on one backend: {hits:?}"
    );
}

#[tokio::test]
async fn gw5_another_first_message_goes_to_the_other_backend() {
    let (a, b) = (up().await, up().await);
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    for n in 1..=2 {
        assert_eq!(ask(&rig, turns("first", n)).await, 200);
    }
    assert_eq!(ask(&rig, turns("second", 1)).await, 200);
    let hits = (a.hits(), b.hits());
    assert!(
        hits == (2, 1) || hits == (1, 2),
        "the new conversation took the other one: {hits:?}"
    );
    for n in 2..=3 {
        assert_eq!(ask(&rig, turns("second", n)).await, 200);
    }
    let after = (a.hits(), b.hits());
    assert!(
        after == (2, 3) || after == (3, 2),
        "and stayed there: {after:?}"
    );
}

#[tokio::test]
async fn gw5_a_down_backend_moves_the_conversation_and_the_new_choice_sticks() {
    let (a, b, c) = (up().await, up().await, up().await);
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
            ("c", &c, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    // Three conversations, one per idle backend, by the usual choice: a, b, c.
    for first in ["one", "two", "three"] {
        assert_eq!(ask(&rig, turns(first, 1)).await, 200);
    }
    assert_eq!((a.hits(), b.hits(), c.hits()), (1, 1, 1));
    a.stop();
    rig.gateway.probe_round().await;
    // "one" lived on a: it moves to b (served longest ago of b, c), and stays on b.
    for n in 2..=4 {
        assert_eq!(ask(&rig, turns("one", n)).await, 200);
    }
    assert_eq!(a.hits(), 1, "nothing more reached the down backend");
    assert_eq!(
        (b.hits(), c.hits()),
        (4, 1),
        "the new choice stuck: not shared out to c"
    );
}

/// GW5h: a retry that gets no answer changes nothing, so the next turn still
/// starts on the first backend. `b` answers a 101 (no final head) and stays up:
/// a turn that started on it would be our 502, not `a`'s relayed 503.
#[tokio::test]
async fn gw5h_a_failed_retry_leaves_the_conversation_on_its_first_backend() {
    let a = Upstream::start(
        &["alpha"],
        Script::Answer {
            status: 503,
            headers: vec![],
            body: b"A503".to_vec(),
        },
    )
    .await;
    let b = Upstream::start(
        &["alpha"],
        Script::Raw(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: x\r\nConnection: Upgrade\r\n\r\n"
                .to_vec(),
        ),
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
    assert_eq!(ask(&rig, turns("hello", 1)).await, 503);
    assert_eq!((a.hits(), b.hits()), (1, 1), "a first, then the retry on b");
    assert_eq!(
        ask(&rig, turns("hello", 2)).await,
        503,
        "the next turn started on the backend whose retry failed"
    );
}

#[tokio::test]
async fn gw5_the_log_names_no_conversation_key() {
    let (a, b) = (up().await, up().await);
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        None,
    )
    .await;
    for n in 1..=2 {
        assert_eq!(ask(&rig, turns("secretfirst", n)).await, 200);
    }
    let lines = rig.log.lines();
    assert!(!lines.is_empty());
    for line in lines {
        let v: serde_json::Value = serde_json::from_str(&line).expect("a JSON line");
        for name in v.as_object().unwrap().keys() {
            assert!(
                !["conversation", "affinity", "sticky", "hash"]
                    .iter()
                    .any(|w| name.contains(w)),
                "a field of the log line names the key: {name}"
            );
        }
        assert!(
            !line.contains("secretfirst"),
            "the prompt is never logged: {line}"
        );
    }
}
