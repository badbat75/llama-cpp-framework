//! GW5e: the stickiness clock restarts when a response ENDS. With a TTL shorter
//! than a response, the next turn of the conversation still lands on the backend
//! that answered the last one.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use pai_gateway::Limits;
use tokio::sync::Notify;

const TTL: Duration = Duration::from_millis(300);

fn turns(n: usize) -> Vec<u8> {
    let mut m = vec![r#"{"role":"user","content":"hello"}"#.to_string()];
    for i in 1..n {
        m.push(format!(r#"{{"role":"assistant","content":"a{i}"}}"#));
        m.push(format!(r#"{{"role":"user","content":"u{i}"}}"#));
    }
    format!(r#"{{"model":"alpha","messages":[{}]}}"#, m.join(",")).into_bytes()
}

#[tokio::test]
async fn gw5e_a_response_longer_than_the_ttl_keeps_the_next_turn_on_its_backend() {
    let release = Arc::new(Notify::new());
    let a = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {\"n\":1}\n\n".to_vec(),
            rest: b"data: [DONE]\n\n".to_vec(),
            release: release.clone(),
        },
    )
    .await;
    let b = Upstream::start(&["alpha"], json_answer("{}")).await;
    let mut limits = Limits::DESIGN;
    limits.affinity_ttl = TTL;
    let rig = rig(
        &[
            ("a", &a, &[("alpha", "p1")][..]),
            ("b", &b, &[("alpha", "p1")][..]),
        ],
        Some(limits),
    )
    .await;
    let auth = rig.bearer();
    // Turn one: the usual choice is a (both idle, by name). Its head and first
    // chunk arrive, then the answer stays open past the TTL: the passing of
    // time is the condition here, so this is the one wait.
    let mut first = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &auth)],
        turns(1),
    )
    .await
    .unwrap();
    assert!(first.next_chunk().await.is_some(), "the first chunk");
    tokio::time::sleep(TTL * 3).await;
    release.notify_one();
    first.all().await;
    assert_eq!((a.hits(), b.hits()), (1, 0), "turn one went to a");
    // Turn two, right after the end: the entry must still be there.
    release.notify_one();
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        &String::from_utf8(turns(2)).unwrap(),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        (a.hits(), b.hits()),
        (2, 0),
        "the next turn stayed on the backend of the last one"
    );
}
