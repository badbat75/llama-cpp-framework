//! GQ2a (ARCHITECTURE.md, "Waiting for a place", GQ2): the four `[Gateway]` keys
//! of `gateway.ini` set the gateway's limits when it starts. Driven through
//! `serve_set`, the service's own entry, over real loopback sockets.

mod common;

use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::relay::*;
use common::{backend, config, drawn, FakeSource, Memory};
use pai_core::bind::Interface;
use pai_gateway::run::{serve_set, Cadence, Net};
use pai_gateway::{LogSink, Source};
use tokio::sync::{oneshot, Notify};

const WAIT: Duration = Duration::from_secs(10);
const PATH: &str = "/v1/chat/completions";

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("a loopback port")
        .local_addr()
        .expect("an address")
        .port()
}

/// A `gateway.ini` in `dir` with `text`.
fn ini(dir: &tempfile::TempDir, text: &str) -> PathBuf {
    let path = dir.path().join("gateway.ini");
    std::fs::write(&path, text).expect("write gateway.ini");
    path
}

fn cadence() -> Cadence {
    Cadence {
        pull: Duration::from_millis(10),
        pull_bound: Duration::from_secs(1),
        probe: Duration::from_millis(10),
        stop_grace: Duration::from_millis(100),
    }
}

/// A net with no interfaces: the file's `Listen` is the one socket.
fn net() -> (Net, tokio::sync::mpsc::UnboundedSender<()>) {
    let (ticks, rx) = tokio::sync::mpsc::unbounded_channel();
    let none: Vec<Interface> = Vec::new();
    let net = Net {
        interfaces: Box::new(move || none.clone()),
        ticks: rx,
        admin_path: None,
        bff_uid: std::sync::Arc::new(|| None),
    };
    (net, ticks)
}

/// A chat body for `model` `alpha`, `pad` bytes of padding.
fn chat_body(pad: &str) -> Vec<u8> {
    format!(r#"{{"model":"alpha","messages":[],"pad":"{pad}"}}"#).into_bytes()
}

/// Polls (bounded) until `GET /v1/models` answers 200 on `addr`: the gateway
/// has pulled the answer and probed the member, so a chat request can route.
async fn until_listed(addr: SocketAddr, auth: &str) {
    let done = tokio::time::timeout(WAIT, async {
        loop {
            if let Ok(live) = send(
                addr,
                "GET",
                "/v1/models",
                &[("authorization", auth)],
                Vec::new(),
            )
            .await
            {
                if live.status == 200 {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(
        done.is_ok(),
        "the gateway never listed the model within the bound"
    );
}

/// Polls (bounded) until `ok` holds.
async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let done = tokio::time::timeout(WAIT, async {
        while !ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(done.is_ok(), "{what} within the bound");
}

/// GQ2a: `InFlight = 1` and `QueueLength = 0` of the file give one place and no
/// queue: with the place held, a second request is answered 429 at once and
/// never reaches the upstream.
#[tokio::test]
async fn gq2a_8_the_file_sets_the_places_and_the_queue() {
    let release = Arc::new(Notify::new());
    let up = Upstream::start(
        &["alpha"],
        Script::Gated {
            release: release.clone(),
            status: 200,
            body: b"{}".to_vec(),
        },
    )
    .await;
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(
        &dir,
        &format!("[Gateway]\nListen = 127.0.0.1:{port}\nInFlight = 1\nQueueLength = 0\n"),
    );
    let key = drawn("0000000e", 0xe2);
    let auth = common::bearer(&key);
    let answer = config(
        &[&key],
        vec![backend("llm", up.addr, "running", &[("alpha", "p1")])],
    );
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(answer));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (net, _ticks) = net();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(path, source, log, cadence(), net, async {
        let _ = stop_rx.await;
    }));
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    until_listed(addr, &auth).await;

    let (held_auth, held_body) = (auth.clone(), chat_body("first"));
    let first = tokio::spawn(async move {
        send(
            addr,
            "POST",
            PATH,
            &[("authorization", held_auth.as_str())],
            held_body,
        )
        .await
    });
    until("the first request holds the one place", || up.hits() == 1).await;

    let second = tokio::time::timeout(
        WAIT,
        send(
            addr,
            "POST",
            PATH,
            &[("authorization", &auth)],
            chat_body("second"),
        ),
    )
    .await
    .expect("the second request is answered within the bound, not held")
    .expect("the second request is transported");
    assert_eq!(second.status, 429, "no place and no queue: 429 at once");
    assert_eq!(
        up.hits(),
        1,
        "the refused request never reaches the upstream"
    );

    release.notify_one();
    let first = first
        .await
        .expect("the first task")
        .expect("the first request is transported");
    assert_eq!(
        first.status, 200,
        "the held request is relayed when released"
    );
    let _ = stop_tx.send(());
    serving
        .await
        .expect("serve did not panic")
        .expect("serve ends cleanly at a stop");
}

/// GQ2a: `BodySize = 1` of the file is a 1 MiB limit: a body of 1 MiB and some
/// bytes is 413 and never relayed (under the 32 MiB default it would be 200).
#[tokio::test]
async fn gq2a_9_the_file_sets_the_body_size() {
    let up = Upstream::start(&["alpha"], json_answer("{}")).await;
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(
        &dir,
        &format!("[Gateway]\nListen = 127.0.0.1:{port}\nBodySize = 1\n"),
    );
    let key = drawn("0000000f", 0xf3);
    let auth = common::bearer(&key);
    let answer = config(
        &[&key],
        vec![backend("llm", up.addr, "running", &[("alpha", "p1")])],
    );
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(answer));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (net, _ticks) = net();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let serving = tokio::spawn(serve_set(path, source, log, cadence(), net, async {
        let _ = stop_rx.await;
    }));
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    until_listed(addr, &auth).await;

    let big = chat_body(&"x".repeat(1024 * 1024));
    let live = tokio::time::timeout(
        WAIT,
        send(addr, "POST", PATH, &[("authorization", &auth)], big),
    )
    .await
    .expect("the answer comes within the bound")
    .expect("the request is transported");
    assert_eq!(
        live.status, 413,
        "a body over 1 MiB is refused under BodySize = 1"
    );
    assert_eq!(up.hits(), 0, "the refused body is never relayed");
    let _ = stop_tx.send(());
    serving
        .await
        .expect("serve did not panic")
        .expect("serve ends cleanly at a stop");
}

/// GQ2a: a figure out of its bounds stops the start, as any bad key of the
/// file does: the start ends with exit code 1 and a text naming the key.
#[tokio::test]
async fn gq2a_10_an_out_of_bounds_figure_stops_the_start_naming_its_key() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    let path = ini(
        &dir,
        &format!("[Gateway]\nListen = 127.0.0.1:{port}\nInFlight = 0\n"),
    );
    let source: Arc<dyn Source> = Arc::new(FakeSource::answering(config(&[], Vec::new())));
    let log: Arc<dyn LogSink> = Arc::new(Memory::default());
    let (net, _ticks) = net();
    let serving = tokio::time::timeout(
        WAIT,
        serve_set(
            path,
            source,
            log,
            cadence(),
            net,
            std::future::pending::<()>(),
        ),
    )
    .await
    .expect("the start ends within the bound, refusing the file");
    let (code, text) = serving.expect_err("InFlight = 0 stops the start");
    assert_eq!(code, 1, "exit code 1");
    assert!(text.contains("InFlight"), "the text names the key: {text}");
}
