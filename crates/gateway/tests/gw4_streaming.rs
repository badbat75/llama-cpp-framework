//! GW4a: streams pass as they come; a client that leaves ends the backend request;
//! the in-flight count returns to zero at every end (ARCHITECTURE.md, "Cancel",
//! "Keeping the client", "Limits").

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use pai_gateway::Limits;
use tokio::sync::Notify;

const ALPHA: &str = r#"{"model":"alpha","messages":[],"stream":true}"#;

fn one_in_flight() -> Limits {
    let mut limits = Limits::DESIGN;
    limits.in_flight = 1;
    limits
}

async fn streaming(release: Arc<Notify>) -> Upstream {
    Upstream::start(
        &["alpha"],
        Script::Stream {
            first: b"data: {\"n\":1}\n\n".to_vec(),
            rest: b"data: {\"n\":2}\n\ndata: [DONE]\n\n".to_vec(),
            release,
        },
    )
    .await
}

#[tokio::test]
async fn gw4_a_chunk_reaches_the_client_before_the_backend_ends() {
    let release = Arc::new(Notify::new());
    let up = streaming(release.clone()).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let mut live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    let first = tokio::time::timeout(WAIT, live.next_chunk())
        .await
        .expect("the first chunk did not arrive while the backend was still open")
        .expect("the stream ended before its first chunk")
        .unwrap();
    assert!(
        String::from_utf8_lossy(&first).contains(r#"{"n":1}"#),
        "{first:?}"
    );
    release.notify_one();
}

#[tokio::test]
async fn gw4_a_stream_is_not_cut_by_a_size_limit() {
    let release = Arc::new(Notify::new());
    release.notify_one();
    let big = vec![b'x'; 2 * 1024 * 1024];
    let up = Upstream::start(
        &["alpha"],
        Script::Stream {
            first: big.clone(),
            rest: b"data: [DONE]\n\n".to_vec(),
            release,
        },
    )
    .await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    let body = live.all().await;
    assert_eq!(body.len(), big.len() + b"data: [DONE]\n\n".len());
}

#[tokio::test]
async fn gw4_a_client_gone_before_headers_closes_the_backend_socket_within_a_second() {
    let up = Upstream::start(&["alpha"], Script::Hang).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let client = tokio::spawn({
        let (addr, auth) = (rig.addr, rig.bearer());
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
    up.wait_hits(1).await;
    client.abort();
    tokio::time::timeout(Duration::from_secs(1), up.gone.notified())
        .await
        .expect("the backend socket stayed open after the client left");
}

#[tokio::test]
async fn gw4_a_client_gone_mid_stream_closes_the_backend_socket_within_a_second() {
    let release = Arc::new(Notify::new());
    let up = streaming(release).await;
    let rig = rig(&[("llm", &up, &[("alpha", "p1")][..])], None).await;
    let mut live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &rig.bearer())],
        ALPHA.into(),
    )
    .await
    .unwrap();
    let _ = tokio::time::timeout(WAIT, live.next_chunk()).await;
    drop(live);
    tokio::time::timeout(Duration::from_secs(1), up.gone.notified())
        .await
        .expect("the backend socket stayed open after the client left mid-stream");
}

#[tokio::test]
async fn gw4_the_slot_is_free_once_a_stream_ends() {
    let release = Arc::new(Notify::new());
    release.notify_one();
    let up = streaming(release).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(one_in_flight()),
    )
    .await;
    let auth = rig.bearer();
    let live = send(
        rig.addr,
        "POST",
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA.into(),
    )
    .await
    .unwrap();
    let _ = live.all().await;
    // The stream's release was spent by the first request: the second is an answer at once.
    up.set(json_answer("{}"));
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200, "the in-flight count did not return to zero");
}

#[tokio::test]
async fn gw4_the_slot_is_free_once_a_client_leaves_mid_stream() {
    let release = Arc::new(Notify::new());
    let up = streaming(release).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(one_in_flight()),
    )
    .await;
    let auth = rig.bearer();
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
    tokio::time::timeout(Duration::from_secs(1), up.gone.notified())
        .await
        .expect("not closed");
    up.set(json_answer("{}"));
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200, "the in-flight count did not return to zero");
}

#[tokio::test]
async fn gw4_the_slot_is_free_once_a_client_leaves_before_headers() {
    let up = Upstream::start(&["alpha"], Script::Hang).await;
    let rig = rig(
        &[("llm", &up, &[("alpha", "p1")][..])],
        Some(one_in_flight()),
    )
    .await;
    let auth = rig.bearer();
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
    up.wait_hits(1).await;
    client.abort();
    tokio::time::timeout(Duration::from_secs(1), up.gone.notified())
        .await
        .expect("not closed");
    up.set(json_answer("{}"));
    let (status, _, _) = post(
        rig.addr,
        "/v1/chat/completions",
        &[("authorization", &auth)],
        ALPHA,
    )
    .await;
    assert_eq!(status, 200, "the in-flight count did not return to zero");
}
